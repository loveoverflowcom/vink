//! One submitted work: read it, then decide. Every command carries the version it was read at;
//! a lost answer is settled by reading again, never by sending again.
use super::outcome::{Finished, hand_over};
use super::pictures::{Missing, PictureViewer, Pictures, picture_id};
use super::state::{
    Command, MESSAGE_LIMIT, NOTE_LIMIT, Settled, Stage, message, settle, stage, uncertain,
};
use super::{Refused, Viewer, author, keep_fresh, title_or_untitled};
use crate::api::work_cases as api;
use crate::contract::work_cases::{AddWorkCaseNote, ConcludeWorkCase, WorkCaseDetail};
use crate::contract::{ApiError, DocumentDto, DraftImage};
use crate::document::ReadingDocument;
use crate::pages::focus_recovery;
use crate::read_events::{WakePolicy, now};
use leptos::prelude::*;
use vink_patterns::{AuthorIdentity, TimeMode, Timestamp};
use vink_ui::{
    ActionState, BackLink, Button, ButtonVariant, ChoiceOption, Dialog, DialogRole, DismissReason,
    FieldMode, Heading, HeadingLevel, Icon, IconName, InlineNotice, LoadingIndicator, RadioGroup,
    RadioVariant, Surface, SurfaceTag, SurfaceTone, TextArea, TextInput, Tone, TypeRole,
};

const PANEL: &str = "mod-decision-title";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reading {
    Loading,
    Ready,
    Failed,
    Gone,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Claim,
    Release,
    Escalate,
    Note,
    Decide,
    Check,
}

/// The panel is locked until a read tells what happened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unknown {
    /// The answer was lost.
    Sent,
    /// The answer said yes or no, but the case could not be read after it.
    Read,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Release,
    Escalate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Notice {
    tone: Tone,
    title: &'static str,
    text: &'static str,
}

const NOT_SENT: Notice = Notice {
    tone: Tone::Warning,
    title: "Chưa gửi được",
    text: "Chữ bạn viết vẫn còn. Hãy gửi lại.",
};
const CHANGED: Notice = Notice {
    tone: Tone::Warning,
    title: "Bài đã thay đổi",
    text: "Đây là trạng thái mới nhất.",
};
const REFUSED: Notice = Notice {
    tone: Tone::Error,
    title: "Chưa ghi được",
    text: "Hãy thử lại, hoặc chuyển bài lên Admin.",
};
const APPEALED: Notice = Notice {
    tone: Tone::Warning,
    title: "Chỉ Admin kết luận được bài này",
    text: "Tác giả đang có phản đối chờ xem xét.",
};
const INVALID: Notice = Notice {
    tone: Tone::Error,
    title: "Chữ này chưa gửi được",
    text: "Hãy bỏ ký tự đặc biệt rồi thử lại.",
};

/// A definite refusal, explained from the state read right after it.
fn explain(command: &Command, error: &ApiError, unchanged: bool) -> Notice {
    match error {
        ApiError::Invalid { .. } => INVALID,
        _ if !unchanged => CHANGED,
        // Still held at the same version, so the refusal is about the work, not the holder.
        ApiError::Forbidden if matches!(command, Command::Approve(_) | Command::Reject(_)) => {
            APPEALED
        }
        _ => REFUSED,
    }
}

async fn send(id: &str, version: i64, command: &Command) -> Result<(), ApiError> {
    let conclude = |verdict, reason| ConcludeWorkCase {
        expected_version: version,
        verdict,
        reason,
    };
    match command {
        Command::Claim => api::claim(id, version).await.map(drop),
        Command::Release => api::release(id, version).await.map(drop),
        Command::Escalate => api::escalate(id, version).await.map(drop),
        Command::Note(note) => api::note(
            id,
            &AddWorkCaseNote {
                expected_version: version,
                note: note.clone(),
            },
        )
        .await
        .map(drop),
        Command::Approve(reason) => {
            let body = conclude("approved", reason.clone());
            settled_as(api::conclude(id, &body).await?.verdict, "approved")
        }
        Command::Reject(reason) => {
            let body = conclude("rejected", Some(reason.clone()));
            settled_as(api::conclude(id, &body).await?.verdict, "rejected")
        }
    }
}

/// An answer about another verdict proves nothing about this one.
fn settled_as(verdict: String, sent: &str) -> Result<(), ApiError> {
    if verdict == sent {
        Ok(())
    } else {
        Err(ApiError::Network)
    }
}

/// The immutable part of the case. The text is drawn again only when this changes.
#[derive(Clone, PartialEq)]
struct Manuscript {
    title: Option<String>,
    document: Option<DocumentDto>,
    images: Vec<DraftImage>,
    author_name: String,
    avatar: Option<crate::contract::profile::AvatarRef>,
    created_at: String,
}

#[derive(Clone, Copy)]
struct Desk {
    id: StoredValue<String>,
    viewer: StoredValue<Viewer>,
    refused: Refused,
    detail: RwSignal<Option<WorkCaseDetail>>,
    reading: RwSignal<Reading>,
    busy: RwSignal<Option<Busy>>,
    unknown: RwSignal<Option<Unknown>>,
    /// The command whose answer was lost, with the state it was sent from.
    lost: StoredValue<Option<(Command, WorkCaseDetail)>>,
    notice: RwSignal<Option<Notice>>,
    /// Leaves for the queue, replacing this address: the case is no longer readable here.
    leave: Callback<()>,
    approve: RwSignal<Option<bool>>,
    text: RwSignal<String>,
    note: RwSignal<String>,
    ask: RwSignal<Option<Ask>>,
    policy: StoredValue<WakePolicy>,
    latest: StoredValue<u64>,
    pictures: Pictures,
}

impl Desk {
    fn new(viewer: Viewer, id: String, refused: Refused, leave: Callback<()>) -> Self {
        Self {
            id: StoredValue::new(id),
            viewer: StoredValue::new(viewer),
            refused,
            detail: RwSignal::new(None),
            reading: RwSignal::new(Reading::Loading),
            busy: RwSignal::new(None),
            unknown: RwSignal::new(None),
            lost: StoredValue::new(None),
            notice: RwSignal::new(None),
            leave,
            approve: RwSignal::new(None),
            text: RwSignal::new(String::new()),
            note: RwSignal::new(String::new()),
            ask: RwSignal::new(None),
            policy: StoredValue::new(WakePolicy::default()),
            latest: StoredValue::new(0),
            pictures: Pictures::new(),
        }
    }

    fn stage_of(self, detail: &WorkCaseDetail) -> Stage {
        self.viewer.with_value(|viewer| {
            stage(
                &detail.state,
                detail.claimed_by.as_deref(),
                &viewer.principal,
            )
        })
    }

    fn ticket(self) -> u64 {
        self.latest.update_value(|n| *n += 1);
        self.latest.get_value()
    }

    /// False for a superseded answer, and for any answer after this case or viewer is gone.
    fn current(self, ticket: u64) -> bool {
        self.latest.try_get_value() == Some(ticket)
    }

    fn show(self, detail: WorkCaseDetail) {
        if self
            .detail
            .with_untracked(|old| old.as_ref() != Some(&detail))
        {
            self.detail.set(Some(detail));
        }
        // Only a real change: setting it again would draw the whole page again, closing the notes
        // and loading every picture a second time.
        if self.reading.get_untracked() != Reading::Ready {
            self.reading.set(Reading::Ready);
        }
        self.unknown.set(None);
        self.lost.set_value(None);
    }

    /// The case is over for this viewer: the queue takes its place and says what happened.
    /// Leaving drops the manuscript, the notes and any typed text with this page.
    fn finish(self, finished: Finished) {
        let scope = self.viewer.with_value(|viewer| viewer.scope.clone());
        hand_over(scope, finished);
        self.leave.run(());
    }

    /// A read that found no readable case.
    fn left(self) {
        if self.detail.with_untracked(Option::is_some) {
            self.finish(Finished::Left);
        } else {
            self.reading.set(Reading::Gone);
        }
    }

    fn read(self) {
        let ticket = self.ticket();
        let id = self.id.get_value();
        self.policy.update_value(WakePolicy::started);
        leptos::task::spawn_local(async move {
            let answer = api::detail(&id).await;
            if !self.current(ticket) {
                return;
            }
            self.policy
                .update_value(|policy| policy.settled(now(), answer.is_ok()));
            match answer {
                Ok(detail) => self.show(detail),
                Err(ApiError::NotFound) => self.left(),
                Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                    self.refused.run(error);
                }
                Err(_) if self.detail.with_untracked(Option::is_some) => {}
                Err(_) => self.reading.set(Reading::Failed),
            }
        });
    }

    fn run(self, kind: Busy, command: Command) {
        let Some(before) = self.detail.get_untracked() else {
            return;
        };
        if self.busy.get_untracked().is_some() || self.unknown.get_untracked().is_some() {
            return;
        }
        let ticket = self.ticket();
        self.busy.set(Some(kind));
        self.notice.set(None);
        leptos::task::spawn_local(async move {
            let answer = send(&before.id, before.version, &command).await;
            if !self.current(ticket) {
                return;
            }
            match answer {
                Ok(()) => self.done(ticket, command, None).await,
                Err(error) if uncertain(&error) => {
                    self.lost.set_value(Some((command, before)));
                    self.check(ticket).await;
                }
                Err(error @ ApiError::Unauthenticated) => self.refused.run(error),
                Err(error) => {
                    let after = api::detail(&before.id).await;
                    if self.current(ticket) {
                        self.after_refusal(&command, &error, &before, after);
                    }
                }
            }
            self.settle_page(ticket);
        });
    }

    fn settle_page(self, ticket: u64) {
        if self.current(ticket) {
            self.busy.set(None);
            self.ask.set(None);
            self.policy
                .update_value(|policy| policy.settled(now(), true));
        }
    }

    fn after_refusal(
        self,
        command: &Command,
        error: &ApiError,
        before: &WorkCaseDetail,
        after: Result<WorkCaseDetail, ApiError>,
    ) {
        match after {
            Ok(after) => {
                let unchanged = after.version == before.version && after.state == before.state;
                self.show(after);
                self.notice.set(Some(explain(command, error, unchanged)));
                focus_recovery(PANEL);
            }
            Err(ApiError::NotFound) => self.left(),
            Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                self.refused.run(error);
            }
            Err(_) => self.unknown.set(Some(Unknown::Read)),
        }
    }

    /// The command is known to be written. `after` is the state already read, if any.
    async fn done(self, ticket: u64, command: Command, after: Option<WorkCaseDetail>) {
        // A saved note leaves the reader where they were writing.
        let next = if matches!(command, Command::Note(_)) {
            "mod-note"
        } else {
            PANEL
        };
        match command {
            // A rejected revision leaves the review scope, so reading it again answers 404.
            Command::Reject(message) => return self.finish(Finished::Rejected(message)),
            Command::Release => {
                self.approve.set(None);
                self.text.set(String::new());
            }
            Command::Note(_) => self.note.set(String::new()),
            Command::Approve(_) => self.text.set(String::new()),
            Command::Claim | Command::Escalate => {}
        }
        let after = match after {
            Some(after) => Ok(after),
            None => {
                let id = self.id.get_value();
                api::detail(&id).await
            }
        };
        if !self.current(ticket) {
            return;
        }
        match after {
            Ok(after) => {
                self.show(after);
                focus_recovery(next);
            }
            Err(ApiError::NotFound) => self.left(),
            Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)) => {
                self.refused.run(error);
            }
            Err(_) => self.unknown.set(Some(Unknown::Read)),
        }
    }

    /// Reads the case to learn what became of the lost command.
    async fn check(self, ticket: u64) {
        let id = self.id.get_value();
        self.busy.set(Some(Busy::Check));
        let now = api::detail(&id).await;
        if !self.current(ticket) {
            return;
        }
        let lost = self.lost.get_value();
        match (now, lost) {
            (Ok(now), Some((command, before))) => {
                let settled = self
                    .viewer
                    .with_value(|viewer| settle(&command, &before, &now, &viewer.principal));
                match settled {
                    Settled::Applied => self.done(ticket, command, Some(now)).await,
                    Settled::NotApplied => {
                        self.show(now);
                        self.notice.set(Some(NOT_SENT));
                    }
                    Settled::Moved => {
                        self.show(now);
                        self.notice.set(Some(CHANGED));
                    }
                }
            }
            (Ok(now), None) => self.show(now),
            (Err(ApiError::NotFound), Some((Command::Reject(_), _))) => {
                self.finish(Finished::MaybeRejected);
            }
            (Err(ApiError::NotFound), _) => self.left(),
            (Err(error @ (ApiError::Unauthenticated | ApiError::Forbidden)), _) => {
                self.refused.run(error);
            }
            (Err(_), Some(_)) => self.unknown.set(Some(Unknown::Sent)),
            (Err(_), None) => self.unknown.set(Some(Unknown::Read)),
        }
    }

    fn check_again(self) {
        if self.busy.get_untracked().is_none() {
            let ticket = self.ticket();
            leptos::task::spawn_local(async move {
                self.check(ticket).await;
                self.settle_page(ticket);
            });
        }
    }

    fn action(self, kind: Busy, label: &'static str) -> Signal<ActionState> {
        Signal::derive(move || match self.busy.get() {
            Some(busy) if busy == kind => ActionState::pending(label),
            Some(_) => ActionState::Disabled { reason: None },
            None => ActionState::Enabled,
        })
    }
}

#[component]
pub(super) fn Case(viewer: Viewer, id: String, refused: Refused) -> impl IntoView {
    let navigate = leptos_router::hooks::use_navigate();
    let leave = Callback::new(move |()| {
        navigate(
            crate::routes::MODERATION_PATH,
            leptos_router::NavigateOptions {
                replace: true,
                ..Default::default()
            },
        );
    });
    let desk = Desk::new(viewer, id, refused, leave);
    desk.read();
    keep_fresh(desk.policy, move || {
        if desk.busy.get_untracked().is_none() && desk.unknown.get_untracked().is_none() {
            desk.read();
        }
    });
    let manuscript = Memo::new(move |_| {
        desk.detail.with(|detail| {
            detail.as_ref().map(|detail| Manuscript {
                title: detail.title.clone(),
                document: detail.document.clone(),
                images: detail.images.clone(),
                author_name: detail.author_name.clone(),
                avatar: detail.avatar.clone(),
                created_at: detail.created_at.clone(),
            })
        })
    });
    view! {
        <div class="vk-mod-bar"><BackLink attr:id="mod-case-back" href=crate::routes::MODERATION_PATH.to_owned() label="Kiểm duyệt" /></div>
        {move || match desk.reading.get() {
            Reading::Loading => view! {
                <crate::ui::PendingRead label="Đang mở bài…" shape=vink_ui::SkeletonShape::Text { lines: 6 } />
            }.into_any(),
            Reading::Failed => view! {
                <crate::ui::empty_state::ReadFailure message="Chưa tải được bài."
                    retry=Callback::new(move |()| { desk.reading.set(Reading::Loading); desk.read(); }) />
            }.into_any(),
            // The same answer for every reason, including a case kept for Admin.
            Reading::Gone => view! { <crate::ui::empty_state::NotFoundContent /> }.into_any(),
            Reading::Ready => view! {
                <div class="vk-mod-workspace">
                    <article id="mod-case-manuscript" class="vk-reader vk-mod-manuscript">
                        {move || manuscript.get().map(|manuscript| manuscript_view(desk, manuscript))}
                    </article>
                    <div id="mod-case-side" class="vk-mod-side"><Side desk /></div>
                </div>
                <PictureViewer pictures=desk.pictures />
            }.into_any(),
        }}
    }
}

fn manuscript_view(desk: Desk, manuscript: Manuscript) -> impl IntoView {
    let title = title_or_untitled(manuscript.title.as_deref());
    let author = author(
        &manuscript.author_name,
        manuscript.avatar.as_ref(),
        &manuscript.created_at,
    );
    let body = manuscript.document.as_ref().map(|document| {
        let mut reading = ReadingDocument::new(document);
        reading.take_leading_title();
        let case = desk.id.get_value();
        desk.pictures.place(&mut reading, &case, &manuscript.images);
        let title_in_body = reading.title_in_body();
        (title_in_body, reading.render(&title).into_any())
    });
    let title_in_body = body.as_ref().is_some_and(|(inside, _)| *inside);
    let missing = body.is_none();
    view! {
        <header class="vk-mod-manuscript__head">
            <Timestamp instant=manuscript.created_at.clone() mode=TimeMode::Social context="Gửi duyệt" />
            {(!title_in_body).then(|| view! {
                <Heading id="mod-case-title" level=HeadingLevel::H1 role=TypeRole::Display attr:tabindex="-1">{title.clone()}</Heading>
            })}
            <AuthorIdentity author />
        </header>
        {body.map(|(_, body)| body)}
        {missing.then(|| view! {
            <InlineNotice tone=Tone::Warning message="Không còn đọc được nội dung bản này." />
        })}
    }
}

#[component]
fn QueueLink() -> impl IntoView {
    view! {
        <a class=ButtonVariant::Tonal.classes() href=crate::routes::MODERATION_PATH>
            <span class="vk-ui-button__label">"Về hàng chờ"</span>
        </a>
    }
}

#[component]
fn Side(desk: Desk) -> impl IntoView {
    let stage = Memo::new(move |_| {
        desk.detail
            .with(|detail| detail.as_ref().map(|detail| desk.stage_of(detail)))
    });
    let panel = move || {
        stage.get().map(|stage| match stage {
            Stage::Free => view! {
                <Heading id=PANEL level=HeadingLevel::H2 role=TypeRole::Title attr:tabindex="-1">"Chưa ai duyệt"</Heading>
                <Button id="mod-claim" state=desk.action(Busy::Claim, "Đang nhận…")
                    on_press=move |_| desk.run(Busy::Claim, Command::Claim)>"Nhận duyệt"</Button>
            }.into_any(),
            Stage::Mine => view! { <Decision desk /> }.into_any(),
            Stage::Other => closed("Người khác đang duyệt", "Bạn vẫn đọc được bài."),
            Stage::Escalated => closed("Đã chuyển lên Admin", "Admin sẽ xử lý tiếp."),
            // Readable after the review means this revision is public.
            Stage::Done => closed("Đã duyệt và công khai", "Độc giả đã đọc được bài này."),
        })
    };
    let mine = move || stage.get() == Some(Stage::Mine);
    view! {
        <Surface tone=SurfaceTone::Low tag=SurfaceTag::Section>
            <div id="mod-decision-panel" class="vk-mod-panel">
                {move || desk.notice.get().map(|notice| view! {
                    <InlineNotice tone=notice.tone title=notice.title message=notice.text />
                })}
                <Show when=move || desk.unknown.get().is_none() fallback=move || view! { <Check desk /> }>
                    {panel}
                </Show>
            </div>
        </Surface>
        <Show when=move || mine() && desk.unknown.get().is_none()>
            <Surface tone=SurfaceTone::Low tag=SurfaceTag::Section>
                <div id="mod-escalate-panel" class="vk-mod-panel">
                    <p>"Không tự quyết được?"</p>
                    <Button id="mod-escalate" variant=ButtonVariant::Tonal has_popup="dialog"
                        state=desk.action(Busy::Escalate, "Đang chuyển…")
                        on_press=move |_| desk.ask.set(Some(Ask::Escalate))>"Chuyển lên Admin"</Button>
                </div>
            </Surface>
        </Show>
        <Show when=move || mine() || desk.detail.with(|d| d.as_ref().is_some_and(|d| !d.notes.is_empty()))>
            <Notes desk writable=Signal::derive(mine) />
        </Show>
        <Confirm desk />
    }
}

fn closed(title: &'static str, text: &'static str) -> AnyView {
    view! {
        <Heading id=PANEL level=HeadingLevel::H2 role=TypeRole::Title attr:tabindex="-1">{title}</Heading>
        <p>{text}</p>
        <QueueLink />
    }
    .into_any()
}

#[component]
fn Check(desk: Desk) -> impl IntoView {
    view! {
        {move || match desk.unknown.get() {
            Some(Unknown::Sent) => view! {
                <InlineNotice tone=Tone::Warning title="Chưa rõ đã gửi được chưa"
                    message="Kiểm tra trước khi gửi lại. Chữ bạn viết vẫn còn." />
            }.into_any(),
            _ => view! {
                <InlineNotice tone=Tone::Warning title="Chưa tải lại được bài"
                    message="Kiểm tra để xem trạng thái mới nhất." />
            }.into_any(),
        }}
        <Button id="mod-check" variant=ButtonVariant::Tonal leading=IconName::Refresh
            state=desk.action(Busy::Check, "Đang kiểm tra…")
            on_press=move |_| desk.check_again()>"Kiểm tra lại"</Button>
    }
}

#[component]
fn Decision(desk: Desk) -> impl IntoView {
    let problem = RwSignal::new(None::<String>);
    let length = Memo::new(move |_| desk.text.with(|text| message(text).chars().count()));
    let missing = Memo::new(move |_| {
        let gone = desk
            .detail
            .with(|detail| detail.as_ref().is_some_and(|d| d.document.is_none()));
        if gone {
            Some(Missing::Unplaced)
        } else {
            desk.pictures.missing()
        }
    });
    let blocked = move || desk.approve.get() == Some(true) && missing.get().is_some();
    let decide = move |_| {
        let Some(approve) = desk.approve.get_untracked() else {
            return;
        };
        let text = desk.text.with_untracked(|text| message(text));
        let count = text.chars().count();
        if count > MESSAGE_LIMIT {
            problem.set(Some(format!("Rút còn tối đa {MESSAGE_LIMIT} ký tự.")));
        } else if !approve && text.is_empty() {
            problem.set(Some("Hãy viết lời nhắn cho tác giả.".into()));
        } else if approve {
            if missing.get_untracked().is_none() {
                let reason = (!text.is_empty()).then_some(text);
                desk.run(Busy::Decide, Command::Approve(reason));
            }
            return;
        } else {
            desk.run(Busy::Decide, Command::Reject(text));
            return;
        }
        focus_recovery("mod-message");
    };
    let mode = Signal::derive(move || {
        if desk.busy.get().is_some() {
            FieldMode::ReadOnly
        } else {
            FieldMode::Editable
        }
    });
    view! {
        <div class="vk-mod-panel__head">
            <Heading id=PANEL level=HeadingLevel::H2 role=TypeRole::Title attr:tabindex="-1">"Bạn đang duyệt"</Heading>
            <Button id="mod-release" variant=ButtonVariant::Text has_popup="dialog"
                state=desk.action(Busy::Release, "Đang gửi…")
                on_press=move |_| desk.ask.set(Some(Ask::Release))>"Thôi duyệt"</Button>
        </div>
        <RadioGroup id="mod-verdict" legend="Quyết định" variant=RadioVariant::Segmented
            options=vec![ChoiceOption::new("approve", "Duyệt"), ChoiceOption::new("reject", "Từ chối")]
            value=Signal::derive(move || desk.approve.get().map(|yes| if yes { "approve" } else { "reject" }.to_owned()))
            disabled=Signal::derive(move || desk.busy.get().is_some())
            on_change=move |value: String| {
                problem.set(None);
                desk.approve.set(Some(value == "approve"));
            } />
        <Show when=move || desk.approve.get().is_some() && !blocked()>
            <div class="vk-mod-field">
                <TextArea id="mod-message" label="Lời nhắn gửi tác giả" rows=3 grow=true
                    value=desk.text mode error=problem described_by=Some("mod-message-need mod-message-count".to_owned())
                    on_input=move |input: TextInput| {
                        problem.set(None);
                        desk.text.set(input.value);
                    } />
                <span id="mod-message-need" class="vk-mod-field__need">
                    {move || if desk.approve.get() == Some(true) { "Không bắt buộc" } else { "Bắt buộc" }}
                </span>
                <span id="mod-message-count" class="vk-mod-field__count" data-over=move || (length.get() > MESSAGE_LIMIT).to_string()>
                    {move || format!("{}/{MESSAGE_LIMIT}", length.get())}
                </span>
            </div>
        </Show>
        <Show when=blocked>
            {move || missing.get().map(missing_view)}
        </Show>
        {move || desk.approve.get().map(|approve| {
            let off = approve && missing.get().is_some();
            let label = if approve { "Duyệt và công khai" } else { "Từ chối" };
            let action = desk.action(Busy::Decide, "Đang gửi…");
            view! {
                <Button id="mod-decide" variant=if approve { ButtonVariant::Filled } else { ButtonVariant::Danger }
                    state=Signal::derive(move || if off { ActionState::Disabled { reason: None } } else { action.get() })
                    on_press=decide>{label}</Button>
            }
        })}
        <Show when=move || desk.busy.get() == Some(Busy::Check)>
            <LoadingIndicator label="Đang kiểm tra đã gửi được chưa" />
        </Show>
    }
}

/// Why this work cannot be made public yet, shown only for the choice it blocks.
fn missing_view(missing: Missing) -> AnyView {
    match missing {
        Missing::Waiting => {
            view! { <LoadingIndicator label="Đang tải ảnh trong bài" /> }.into_any()
        }
        Missing::Unplaced => view! {
            <InlineNotice tone=Tone::Warning title="Không hiển thị được đủ bài"
                message="Bạn cần xem đủ nội dung trước khi công khai bài." />
        }
        .into_any(),
        Missing::Failed(index) => view! {
            <InlineNotice tone=Tone::Warning title=format!("Ảnh {} chưa tải được", index + 1)
                message="Bạn cần xem đủ ảnh trước khi công khai bài." />
            <Button id="mod-to-image" variant=ButtonVariant::Tonal
                on_press=move |_| focus_recovery(picture_id(index))>{format!("Đến ảnh {}", index + 1)}</Button>
        }
        .into_any(),
    }
}

/// Low priority by design: closed until opened, below everything else.
#[component]
fn Notes(desk: Desk, writable: Signal<bool>) -> impl IntoView {
    let problem = RwSignal::new(None::<String>);
    let save = move |_| {
        let text = desk.note.with_untracked(|note| note.trim().to_owned());
        if text.is_empty() {
            problem.set(Some("Hãy viết ghi chú.".into()));
        } else if text.chars().count() > NOTE_LIMIT {
            problem.set(Some("Rút còn tối đa 2.000 ký tự.".into()));
        } else {
            return desk.run(Busy::Note, Command::Note(text));
        }
        focus_recovery("mod-note");
    };
    let notes = move || {
        desk.detail
            .with(|detail| detail.as_ref().map(|d| d.notes.clone()).unwrap_or_default())
    };
    view! {
        <details id="mod-note-panel" class="vk-mod-notes">
            <summary><span>"Ghi chú nội bộ"</span><Icon name=IconName::ExpandMore /></summary>
            <div class="vk-mod-notes__body">
                <p id="mod-note-who">"Chỉ bạn và Admin thấy"</p>
                <Show when=move || !notes().is_empty()>
                    <ul>
                        <For each=notes key=|note| note.id.clone() children=|note| view! {
                            <li><p class="wrap-anywhere">{note.note}</p>
                                <Timestamp instant=note.created_at mode=TimeMode::Social context="Ghi lúc" /></li>
                        } />
                    </ul>
                </Show>
                <Show when=move || writable.get()>
                    <div class="vk-mod-field vk-mod-field--quiet">
                        <TextArea id="mod-note" label="Ghi chú mới" rows=2 grow=true value=desk.note error=problem
                            described_by=Some("mod-note-who".to_owned())
                            on_input=move |input: TextInput| { problem.set(None); desk.note.set(input.value); } />
                    </div>
                    <Button id="mod-note-save" variant=ButtonVariant::Text state=desk.action(Busy::Note, "Đang lưu…")
                        on_press=save>"Lưu"</Button>
                </Show>
            </div>
        </details>
    }
}

#[component]
fn Confirm(desk: Desk) -> impl IntoView {
    // Keeps its words while it closes.
    let last = RwSignal::new(Ask::Release);
    Effect::new(move |_| {
        if let Some(ask) = desk.ask.get() {
            last.set(ask);
        }
    });
    let busy = Signal::derive(move || desk.busy.get().is_some());
    let words = move || match last.get() {
        Ask::Release => (
            "Thôi duyệt bài này?",
            "Bài trở lại hàng chờ để người khác duyệt. Lời nhắn đang viết sẽ mất.",
            "Thôi duyệt",
        ),
        Ask::Escalate => (
            "Chuyển lên Admin?",
            "Bạn sẽ không duyệt được bài này nữa.",
            "Chuyển lên Admin",
        ),
    };
    view! {
        <Dialog id="mod-confirm" role=DialogRole::AlertDialog open=Signal::derive(move || desk.ask.get().is_some())
            title=Signal::derive(move || words().0.to_owned()) context=Signal::derive(move || words().1.to_owned())
            block_dismiss=busy on_dismiss=move |_: DismissReason| desk.ask.set(None)
            actions=move || view! {
                <Button id="mod-confirm-cancel" variant=ButtonVariant::Text autofocus=true
                    state=Signal::derive(move || if busy.get() { ActionState::Disabled { reason: None } } else { ActionState::Enabled })
                    on_press=move |_| desk.ask.set(None)>"Hủy"</Button>
                <Button id="mod-confirm-go"
                    state=Signal::derive(move || if busy.get() { ActionState::pending("Đang gửi…") } else { ActionState::Enabled })
                    on_press=move |_| match last.get_untracked() {
                        Ask::Release => desk.run(Busy::Release, Command::Release),
                        Ask::Escalate => desk.run(Busy::Escalate, Command::Escalate),
                    }>{move || words().2}</Button>
            } />
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_is_explained_from_the_state_read_after_it() {
        let reject = Command::Reject("Ghi rõ nguồn".into());
        assert_eq!(explain(&reject, &ApiError::Forbidden, true), APPEALED);
        assert_eq!(explain(&reject, &ApiError::Forbidden, false), CHANGED);
        assert_eq!(
            explain(&Command::Claim, &ApiError::Forbidden, true),
            REFUSED,
            "only a decision is held back by an appeal"
        );
        let conflict = ApiError::Unexpected { status: 409 };
        assert_eq!(explain(&reject, &conflict, false), CHANGED);
        assert_eq!(explain(&reject, &conflict, true), REFUSED);
        let invalid = ApiError::Invalid { field: None };
        assert_eq!(explain(&reject, &invalid, true), INVALID);
    }

    #[test]
    fn an_answer_about_another_verdict_is_not_a_success() {
        assert_eq!(settled_as("approved".into(), "approved"), Ok(()));
        assert!(uncertain(
            &settled_as("rejected".into(), "approved").unwrap_err()
        ));
    }
}
