use std::collections::HashMap;

use leptos::{prelude::*, task::spawn_local};
use vink_ui::{
    ActionState, ActionSurface, Button, ButtonVariant, IconButton, IconName, LoadingVariant,
    LoadingView, SkeletonShape,
};
use wasm_bindgen::JsCast;

use crate::{
    account::Session,
    api,
    contract::{ApiError, SavedWorkRow, SavedWorkState, SavedWorksPage},
    read_lifecycle::{Intent, PageChain, ReadOwner, ReadTicket},
    ui::{
        adapters::author_name,
        empty_state::{EmptyArtwork, EmptyState},
    },
};

use super::{NeutralSaved, VerifiedOwner};

const HEADING: &str = "saved-heading";
const MAX_PAGES: usize = 500;
const PREVIEW_LIMIT: usize = 3;
const PREVIEW_HEADING: &str = "saved-preview-heading";

use crate::profile_return::{focus_return, remember_return, return_pages};

pub(super) fn focus_denied_return(path: &str) {
    focus_return(path, None);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RowAction {
    Writing,
    Checking,
    Retry,
    Uncertain,
}

struct List {
    reads: ReadOwner<String>,
    chain: PageChain,
    rows: Vec<SavedWorkRow>,
    actions: HashMap<String, RowAction>,
    initial_error: bool,
    append_error: bool,
    notice: Option<String>,
    notice_revision: u64,
}

impl List {
    fn new(scope: String) -> Self {
        Self {
            reads: ReadOwner::new(scope),
            chain: PageChain::default(),
            rows: Vec::new(),
            actions: HashMap::new(),
            initial_error: false,
            append_error: false,
            notice: None,
            notice_revision: 0,
        }
    }

    fn start_page(&mut self, intent: Intent) -> Option<ReadTicket<String>> {
        let cursor = (intent == Intent::Append)
            .then(|| self.chain.next_cursor.clone())
            .flatten();
        self.reads.begin(intent, cursor)
    }

    fn accept_page(&mut self, ticket: &ReadTicket<String>, page: SavedWorksPage) -> bool {
        let ids = page.items.iter().map(|item| item.work_id().to_owned());
        let valid = page.items.len() <= 20
            && page.items.iter().all(|row| row.generation() > 0)
            && self
                .chain
                .accept_page(&self.reads, ticket, ids, page.next_cursor);
        if valid {
            if ticket.intent == Intent::Append {
                self.rows.extend(page.items);
            } else {
                self.rows = page.items;
            }
        }
        self.reads.finish(ticket);
        valid
    }
}

#[derive(Clone, Copy)]
struct ListOwner {
    state: RwSignal<List>,
    explanation: RwSignal<Option<String>>,
    actor: StoredValue<VerifiedOwner>,
    path: &'static str,
    session: Session,
    on_denied: Callback<()>,
}

impl ListOwner {
    fn new(actor: StoredValue<VerifiedOwner>, on_denied: Callback<()>, path: &'static str) -> Self {
        Self {
            state: RwSignal::new(List::new(actor.get_value().scope)),
            explanation: RwSignal::new(None),
            actor,
            path,
            session: Session::current(),
            on_denied,
        }
    }

    fn preview(self) -> bool {
        self.path == crate::routes::ME_PATH
    }

    fn heading(self) -> &'static str {
        if self.preview() {
            PREVIEW_HEADING
        } else {
            HEADING
        }
    }

    fn scope(self) -> Option<VerifiedOwner> {
        let owner = self.actor.try_get_value()?;
        (self
            .session
            .profile_scope
            .try_get_untracked()
            .flatten()
            .as_ref()
            == Some(&owner.scope))
        .then_some(owner)
    }

    fn live(self) -> bool {
        self.scope().is_some() && self.state.try_with_untracked(|_| ()).is_some()
    }

    fn fence(self, error: &ApiError) -> bool {
        if matches!(error, ApiError::Unauthenticated | ApiError::Forbidden) {
            self.on_denied.run(());
            return true;
        }
        false
    }

    fn read(self, intent: Intent) {
        let Some(owner) = self.scope() else {
            return;
        };
        let Some(ticket) = self
            .state
            .try_update(|list| {
                let ticket = list.start_page(intent)?;
                list.append_error = false;
                list.initial_error = false;
                Some(ticket)
            })
            .flatten()
        else {
            return;
        };
        let path = self.path;
        let append = intent == Intent::Append;
        let depth = if append || self.preview() {
            1
        } else {
            return_pages(path, &owner.scope).clamp(1, MAX_PAGES)
        };
        spawn_local(async move {
            let principal = &owner.principal;
            let first = api::load_saved_works(ticket.cursor.as_deref(), principal).await;
            if !self.live()
                || !self
                    .state
                    .with_untracked(|list| list.reads.accepts(&ticket))
            {
                return;
            }
            if first.as_ref().is_err_and(|error| self.fence(error)) {
                return;
            }
            if self.preview() {
                // Keep only visible rows. After an ACK, revalidate the next work before
                // showing it instead of revealing a previously fetched fourth card.
                self.state.update(|list| {
                    let ok = match first {
                        Ok(page) => {
                            let valid = list.accept_page(&ticket, page);
                            list.rows.truncate(PREVIEW_LIMIT);
                            valid
                        }
                        Err(_) => {
                            list.reads.finish(&ticket);
                            false
                        }
                    };
                    list.initial_error = !ok && list.rows.is_empty();
                    list.append_error = !ok && !list.rows.is_empty();
                });
                if intent == Intent::Initial {
                    focus_return("preview", Some(owner.scope));
                }
                return;
            }
            if append {
                self.state.update(|list| {
                    list.append_error = match first {
                        Ok(page) => !list.accept_page(&ticket, page),
                        Err(_) => {
                            list.reads.finish(&ticket);
                            true
                        }
                    };
                });
                if self
                    .state
                    .with_untracked(|list| list.chain.next_cursor.is_none())
                {
                    keep_tail_focus(self);
                }
                return;
            }

            // Rebuild the already visited depth with new, session-bound cursors. None of the
            // old row projections or cursors are eligible to render, even while waiting.
            let mut fresh = List::new(owner.scope.clone());
            let head = fresh.start_page(Intent::Initial).expect("empty read owner");
            let mut failed = !first.is_ok_and(|page| fresh.accept_page(&head, page));
            for _ in 1..depth {
                let Some(next) = fresh.start_page(Intent::Append).filter(|_| !failed) else {
                    break;
                };
                let result = api::load_saved_works(next.cursor.as_deref(), principal).await;
                if !self.live()
                    || !self
                        .state
                        .with_untracked(|list| list.reads.accepts(&ticket))
                {
                    return;
                }
                if result.as_ref().is_err_and(|error| self.fence(error)) {
                    return;
                }
                if !result.is_ok_and(|page| fresh.accept_page(&next, page)) {
                    failed = true;
                }
            }
            fresh.initial_error = failed && fresh.chain.pages == 0;
            fresh.append_error = failed && fresh.chain.pages > 0;
            fresh.reads.invalidate();
            self.state.set(fresh);
            focus_return(path, Some(owner.scope));
        });
    }

    fn operate(self, work: String, check_only: bool) {
        let Some(owner) = self.scope() else {
            return;
        };
        let Some((generation, readable)) = self
            .state
            .try_update(|list| {
                match (check_only, list.actions.get(&work)) {
                    (true, Some(RowAction::Uncertain)) | (false, None | Some(RowAction::Retry)) => {
                    }
                    _ => return None,
                }
                let row = list.rows.iter().find(|row| row.work_id() == work)?;
                let generation = row.generation();
                let readable = matches!(row, SavedWorkRow::Readable { .. });
                if self.preview() {
                    // A new intent supersedes any refill started before this write.
                    list.reads.invalidate();
                    list.append_error = false;
                }
                list.actions.insert(
                    work.clone(),
                    if check_only {
                        RowAction::Checking
                    } else {
                        RowAction::Writing
                    },
                );
                Some((generation, readable))
            })
            .flatten()
        else {
            return;
        };
        if check_only
            || document().active_element().is_some_and(|active| {
                document()
                    .get_element_by_id(&format!("saved-row-{work}"))
                    .is_some_and(|row| row.contains(Some(&active)))
            })
        {
            // Recovery controls disappear while checking; park focus at the stable action
            // before replacing the row state. A later ACK can then move it to a neighbor.
            if let Some(button) = document()
                .get_element_by_id(&format!("saved-remove-{work}"))
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            {
                let _ = button.focus();
            }
        }
        spawn_local(async move {
            let principal = &owner.principal;
            let confirmed = if check_only {
                api::reconcile_saved_work(&work, principal).await
            } else {
                let write = api::set_saved_work(&work, false, generation, principal).await;
                if !self.live() {
                    return;
                }
                match write {
                    Ok(ack) if !ack.saved && ack.generation > generation => Ok(ack),
                    Err(ApiError::GenerationConflict { .. }) => {
                        self.state.update(|list| {
                            list.actions.insert(work.clone(), RowAction::Checking);
                        });
                        api::reconcile_saved_work(&work, principal).await
                    }
                    Ok(_)
                    | Err(
                        ApiError::Network
                        | ApiError::Unavailable
                        | ApiError::Unexpected {
                            status: 0 | 500..=599,
                        },
                    ) => {
                        self.set_action(work, RowAction::Uncertain);
                        return;
                    }
                    Err(error) => {
                        if !self.fence(&error) {
                            self.set_action(work, RowAction::Retry);
                        }
                        return;
                    }
                }
            };
            if !self.live() {
                return;
            }
            match confirmed {
                Ok(SavedWorkState {
                    saved: false,
                    generation: current,
                }) if current > generation => {
                    self.remove_confirmed(work, readable);
                }
                Ok(SavedWorkState {
                    saved: true,
                    generation: current,
                }) if current >= generation => {
                    // Keep the membership, advance only this pair's generation. The next
                    // DELETE still needs a deliberate press by the user.
                    self.state.update(|list| {
                        if let Some(row) = list.rows.iter_mut().find(|row| row.work_id() == work) {
                            match row {
                                SavedWorkRow::Readable { generation, .. } => *generation = current,
                                SavedWorkRow::Hidden(work) | SavedWorkRow::AuthorDeleted(work) => {
                                    work.generation = current
                                }
                            }
                        }
                        list.actions.insert(work, RowAction::Retry);
                    });
                }
                Err(error) if self.fence(&error) => {}
                _ => self.set_action(work, RowAction::Uncertain),
            }
        });
    }

    fn set_action(self, work: String, action: RowAction) {
        self.state.update(|list| {
            list.actions.insert(work, action);
        });
    }

    fn remove_confirmed(self, work: String, readable: bool) {
        let active = document().active_element();
        let row_id = format!("saved-row-{work}");
        let focus_lost = active.as_ref().is_some_and(|active| {
            document()
                .get_element_by_id(&row_id)
                .is_some_and(|row| row.contains(Some(active)))
        });
        let Some((target, revision)) = self
            .state
            .try_update(|list| {
                let index = list.rows.iter().position(|row| row.work_id() == work)?;
                list.rows.remove(index);
                list.actions.remove(&work);
                let target = list
                    .rows
                    .get(index)
                    .or_else(|| index.checked_sub(1).and_then(|n| list.rows.get(n)));
                let target = target.map(|row| {
                    let prefix = if matches!(row, SavedWorkRow::Readable { .. }) {
                        if self.preview() {
                            "preview-open"
                        } else {
                            "saved-open"
                        }
                    } else {
                        "saved-remove"
                    };
                    format!("{prefix}-{}", row.work_id())
                });
                list.notice_revision += 1;
                list.notice = Some("Đã bỏ lưu.".into());
                Some((target, list.notice_revision))
            })
            .flatten()
        else {
            return;
        };
        if focus_lost {
            let fallback = if self.preview() {
                PREVIEW_HEADING
            } else if target.is_none()
                && self
                    .state
                    .with_untracked(|list| list.chain.next_cursor.is_none())
            {
                "saved-empty-heading"
            } else {
                HEADING
            };
            focus_after_render(self, target.unwrap_or_else(|| fallback.into()), active);
        }
        if self.preview() && self.state.with_untracked(|list| list.actions.is_empty()) {
            self.read(Intent::Refresh);
        }
        if readable {
            spawn_local(async move {
                let title = api::readable_saved_title(&work).await;
                if self.live()
                    && let Some(title) = title
                {
                    self.state.update(|list| {
                        if list.notice_revision == revision && list.notice.is_some() {
                            list.notice = Some(format!("Đã bỏ lưu “{title}”."));
                        }
                    });
                }
            });
        }
        set_timeout(
            move || {
                self.state.try_update(|list| {
                    if list.notice_revision == revision {
                        list.notice = None;
                    }
                });
            },
            std::time::Duration::from_secs(6),
        );
    }
}

fn focus_after_render(owner: ListOwner, target: String, source: Option<web_sys::Element>) {
    request_animation_frame(move || {
        if !owner.live() || window().location().pathname().as_deref() != Ok(owner.path) {
            return;
        }
        let active = document().active_element();
        if active
            .as_ref()
            .is_some_and(|el| el.tag_name() == "BODY" || source.as_ref() == Some(el))
            && let Some(el) = document()
                .get_element_by_id(&target)
                .or_else(|| document().get_element_by_id(owner.heading()))
                .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = el.focus();
        }
    });
}

fn keep_tail_focus(owner: ListOwner) {
    let focused = document()
        .active_element()
        .filter(|el| matches!(el.id().as_str(), "saved-more" | "saved-append-retry"));
    if focused.is_some() {
        focus_after_render(owner, "saved-tail".into(), focused);
    }
}

#[component]
pub(super) fn SavedPreview(
    owner: StoredValue<VerifiedOwner>,
    on_denied: Callback<()>,
) -> impl IntoView {
    use vink_ui::{Icon, Link, LinkVariant};
    let list = ListOwner::new(owner, on_denied, crate::routes::ME_PATH);
    let state = list.state;
    let populated = Memo::new(move |_| state.with(|s| !s.rows.is_empty()));
    let failed = move || state.with(|s| s.initial_error || s.append_error);
    let loading = move || state.with(|s| s.reads.in_flight_intent().is_some());
    Effect::new(move |_| list.read(Intent::Initial));
    view! {
        <section class="min-w-0" aria-labelledby=PREVIEW_HEADING>
            <div class="vk-library-head">
                <h2 id=PREVIEW_HEADING class="vk-profile-section__heading" tabindex="-1">
                    <Icon name=IconName::Bookmark />"Đã lưu"
                </h2>
                <Show when=move || populated.get()>
                    <Link attr:id="saved-profile-link" attr:data-profile-return="true"
                        variant=LinkVariant::Standalone href=crate::account::SAVED_HREF>"Xem tất cả"<Icon name=IconName::ExpandMore /></Link>
                </Show>
            </div>
            <Show when=move || populated.get()>
                <ul id="saved-preview" class="vk-library-list">
                    <For each=move || state.with(|s| s.rows.iter().map(|row|
                        (row.work_id().to_owned(), matches!(row, SavedWorkRow::Readable {..}))
                    ).collect::<Vec<_>>()) key=Clone::clone children=move |(work, readable)| {
                        if readable {
                            let row = row_signal(state, StoredValue::new(work));
                            view! { <li>{move || row.get().map(|r| super::preview::saved_card(owner, r))}</li> }.into_any()
                        } else {
                            view! { <Row list work /> }.into_any()
                        }
                    } />
                </ul>
            </Show>
            <Show when=failed>
                <p role="alert">"Chưa tải được mục Đã lưu."</p>
                <Button id="preview-retry" variant=ButtonVariant::Tonal leading=IconName::Refresh
                    on_press=move |_| list.read(Intent::Initial)>"Thử lại"</Button>
            </Show>
            <Show when=move || !populated.get() && !failed()>
                {move || if loading() || state.with(|s| s.chain.pages == 0) {
                    view! { <crate::ui::PendingRead label="Đang tải danh sách…" /> }.into_any()
                } else {
                    view! { <EmptyState compact=true id="saved-preview-empty" hook="vk-library-empty"
                        artwork=EmptyArtwork::SavedPreview message="Bạn chưa lưu bài nào." /> }.into_any()
                }}
            </Show>
            <p id="saved-snack" role="status">{move || state.with(|s| s.notice.clone())}</p>
            <SavedExplanation list />
        </section>
    }
}

#[component]
pub(in crate::pages::saved_profile) fn SavedList(
    owner: VerifiedOwner,
    on_denied: Callback<()>,
) -> impl IntoView {
    let list = ListOwner::new(
        StoredValue::new(owner),
        on_denied,
        crate::account::SAVED_HREF,
    );
    let state = list.state;
    let initial = Memo::new(move |_| state.with(|list| list.chain.pages == 0));
    let gate = vink_ui::use_loading_gate(
        Signal::derive(move || initial.get() && !state.with(|s| s.initial_error)),
        vink_ui::Clock::Browser,
    );
    let empty = Memo::new(move |_| {
        state.with(|list| {
            list.chain.pages > 0 && list.rows.is_empty() && list.chain.next_cursor.is_none()
        })
    });
    let more = Memo::new(move |_| state.with(|list| list.chain.next_cursor.is_some()));
    Effect::new(move |_| list.read(Intent::Initial));
    view! {

        <Show when=move || initial.get()>
            <div id="saved-initial">
                {move || if state.with(|list| list.initial_error) {
                    view! {
                        <p role="alert">"Chưa tải được danh sách Đã lưu."</p>
                        <Button id="saved-retry" leading=vink_ui::IconName::Refresh variant=ButtonVariant::Tonal on_press=move |_| list.read(Intent::Initial)>"Thử lại"</Button>
                    }.into_any()
                } else {
                    view! {
                        <p role="status" class:vk-ui-visually-hidden=move || !gate.slow.get()>{move || if gate.slow.get() { "Vẫn đang tải…" } else { "Đang tải danh sách…" }}</p>
                        <Show when=move || gate.visible.get()>
                            <div class="vk-saved-skeleton" aria-hidden="true">{(0..3).map(|_| view! { <LoadingView variant=LoadingVariant::Shimmer(SkeletonShape::Card) /> }).collect_view()}</div>
                        </Show>
                    }.into_any()
                }}
            </div>
        </Show>
        <Show when=move || empty.get()>
            <EmptyState region=true artwork=EmptyArtwork::Saved title="Bạn chưa lưu bài nào."
                title_id="saved-empty-heading" message="Bấm Lưu ở cuối một tác phẩm để đọc lại sau ở đây.">
                <a class=ButtonVariant::Tonal.classes() href="/">"Khám phá tác phẩm"</a>
            </EmptyState>
        </Show>
        <ul id="saved-list" class="vk-saved-list">
            <For each=move || state.with(|list| list.rows.iter().map(|row| row.work_id().to_owned()).collect::<Vec<_>>())
                key=Clone::clone
                children=move |work| view! { <Row list work /> }
            />
        </ul>
        <div id="saved-tail" tabindex="-1">
            <Show when=move || state.with(|list| list.append_error)>
                <p role="alert">"Chưa tải thêm được. Các bài đã tải vẫn ở nguyên."</p>
            </Show>
            <Show when=move || more.get()>
                <Button id="saved-more" variant=ButtonVariant::Tonal
                    state=Signal::derive(move || if state.with(|list| list.reads.in_flight_intent() == Some(Intent::Append)) {
                        ActionState::pending("Đang tải thêm…")
                    } else { ActionState::Enabled })
                    on_press=move |_| list.read(Intent::Append)>
                    {move || if state.with(|list| list.append_error) { "Thử lại" } else { "Xem thêm" }}
                </Button>
            </Show>
        </div>
        <p id="saved-snack" role="status">{move || state.with(|list| list.notice.clone())}</p>
        <SavedExplanation list />
    }
}

// One dialog for the whole list. Derive its copy from the current private projection
// so that a refresh or a changed session cannot leave a stale name in the modal.
#[component]
fn SavedExplanation(list: ListOwner) -> impl IntoView {
    use vink_ui::{Dialog, DismissPolicy};
    let selected = list.explanation;
    let details = Memo::new(move |_| {
        let id = selected.get()?;
        list.state.with(|state| {
            let row = state.rows.iter().find(|row| row.work_id() == id)?;
            let (title, work, reason) = match row {
                SavedWorkRow::Hidden(work) => (super::HIDDEN, work, "hiện không công khai"),
                SavedWorkRow::AuthorDeleted(work) => (super::DELETED, work, "không còn trên Vink"),
                SavedWorkRow::Readable { .. } => return None,
            };
            let subject = work
                .author
                .as_ref()
                .and_then(|author| {
                    let (name, _) = author_name("", Some(author));
                    (!crate::ui::adapters::neutral_label(Some(author), false)
                        && !name.trim().is_empty())
                    .then(|| format!("Bài viết của {name}"))
                })
                .unwrap_or_else(|| "Bài viết này".to_owned());
            Some((
                title,
                format!("{subject} {reason}. Bạn có muốn gỡ bài này khỏi danh sách Đã lưu không?"),
            ))
        })
    });
    let open = Signal::derive(move || details.with(Option::is_some));
    let title = Signal::derive(move || {
        details.with(|d| {
            d.as_ref()
                .map(|(title, _)| title.to_string())
                .unwrap_or_default()
        })
    });
    let context = Signal::derive(move || {
        details.with(|d| d.as_ref().map(|(_, body)| body.clone()).unwrap_or_default())
    });
    let close = move || selected.set(None);
    view! {
        <Dialog id="saved-explanation" open title context icon=IconName::VisibilityOff
            dismiss=DismissPolicy::EscapeAndOutside on_dismiss=move |_| close()
            actions=move || view! {
                <Button id="saved-explanation-close" variant=ButtonVariant::Text autofocus=true
                    on_press=move |_| close()>"Đóng"</Button>
                <Button id="saved-explanation-remove" variant=ButtonVariant::Filled
                    on_press=move |_| {
                        if open.get_untracked() && let Some(work) = selected.get_untracked() {
                            close();
                            list.operate(work, false);
                        }
                    }>"Bỏ lưu"</Button>
            }
        />
    }
}

fn row_signal(state: RwSignal<List>, id: StoredValue<String>) -> Memo<Option<SavedWorkRow>> {
    Memo::new(move |_| {
        state.with(|list| {
            list.rows
                .iter()
                .find(|row| row.work_id() == id.get_value())
                .cloned()
        })
    })
}

#[component]
fn Row(list: ListOwner, work: String) -> impl IntoView {
    let id = StoredValue::new(work.clone());
    let state = list.state;
    let row = row_signal(state, id);
    let action = Memo::new(move |_| state.with(|list| list.actions.get(&id.get_value()).copied()));
    let label = Signal::derive(move || {
        row.with(|row| match row {
            Some(SavedWorkRow::Readable { title, .. }) => format!("Bỏ lưu: {title}"),
            Some(SavedWorkRow::AuthorDeleted(_)) => "Bỏ lưu nội dung đã được tác giả xoá".into(),
            Some(SavedWorkRow::Hidden(_)) => "Bỏ lưu nội dung đã ẩn".into(),
            None => "Bỏ lưu".into(),
        })
    });
    let phase = Signal::derive(move || match action.get() {
        Some(RowAction::Writing) => ActionState::pending("Đang bỏ lưu…"),
        Some(RowAction::Checking) => ActionState::pending("Đang kiểm tra…"),
        Some(RowAction::Uncertain | RowAction::Retry) => ActionState::Disabled { reason: None },
        None => ActionState::Enabled,
    });
    let explain_state = Signal::derive(move || {
        if action.get().is_some() {
            ActionState::Disabled { reason: None }
        } else {
            ActionState::Enabled
        }
    });
    let explain = move |message: &'static str, work: crate::contract::UnreadableSavedWork| {
        view! {
            <Button id=format!("saved-explain-{}", id.get_value()) variant=ButtonVariant::Text
                has_popup="dialog" state=explain_state
                on_press=move |_| list.explanation.set(Some(id.get_value()))>
                <NeutralSaved message work />
            </Button>
        }
        .into_any()
    };
    let neutral = Memo::new(move |_| {
        row.with(|row| {
            matches!(
                row,
                Some(SavedWorkRow::Hidden(_) | SavedWorkRow::AuthorDeleted(_))
            )
        })
    });
    view! {
        <li id=format!("saved-row-{work}") class="vk-public-row vk-saved-row wrap-anywhere">
            <div class="vk-public-row__card vk-saved-card" data-neutral=move || neutral.get().then_some("true")>
                <div class="vk-saved-row__body">
                    {move || match row.get() {
                        Some(SavedWorkRow::Readable { title, form, published_at, excerpt, author, .. }) => {
                            let work = id.get_value();
                            let image = crate::ui::adapters::author_image(Some(&author));
                            let (byline, _) = author_name("", Some(&author));
                            let neutral = crate::ui::adapters::neutral_label(Some(&author), false);
                            view! {
                                <h3 class="vk-public-row__title m-0 wrap-anywhere">
                                    <a id=format!("saved-open-{work}") class="vk-public-row__link"
                                        href=crate::routes::Page::Work.href(&work,Some(&title)) on:click=move |event| {
                                            if super::super::super::is_primary_link_click(&event)
                                                && let Some(actor) = list.scope()
                                            {
                                                let pages = state.with_untracked(|list| list.chain.pages);
                                                remember_return(list.path, &actor.scope, &work, pages);
                                            }
                                        }>{title.clone()}</a>
                                </h3>
                                // The served publication's public excerpt, as on the Account preview.
                                {excerpt.map(|text| view! { <p class="vk-library-excerpt vk-saved-row__excerpt">{text}</p> })}
                                // One line: who wrote it, its form and when it was published. When the
                                // membership was made is the list's order, not a fact worth a line.
                                <p class="vk-saved-row__meta">
                                    <span class="vk-saved-byline" data-neutral=neutral.then_some("true")>
                                        <vink_ui::Avatar name=if neutral { String::new() } else { byline.clone() }
                                            image=Signal::stored(image) size=vink_ui::AvatarSize::Small decorative=true />
                                        <span class="vk-saved-byline__name">{byline}</span>
                                    </span>
                                    {form.map(|form| view! { <span class="vk-saved-row__fact"><span aria-hidden="true">"·"</span>{form}</span> })}
                                    {published_at.map(|at| view! {
                                        <span class="vk-saved-row__fact"><span aria-hidden="true">"·"</span>
                                            <vink_patterns::Timestamp instant=at class="vk-feed-date" context="Đăng" /></span>
                                    })}
                                </p>
                            }.into_any()
                        }
                        Some(SavedWorkRow::Hidden(work)) => explain(super::HIDDEN, work),
                        Some(SavedWorkRow::AuthorDeleted(work)) => explain(super::DELETED, work),
                        None => ().into_any(),
                    }}
                </div>
                <div class="vk-saved-row__action">
                    <IconButton id=format!("saved-remove-{}", id.get_value()) icon=IconName::Bookmark label=label
                        surface=ActionSurface::Standard state=phase on_press=move |_| list.operate(id.get_value(), false) />
                </div>
                {move || match action.get() {
                    Some(RowAction::Writing) => view! {
                        <p class="vk-ui-visually-hidden" role="status">"Đang bỏ lưu…"</p>
                    }.into_any(),
                    Some(RowAction::Checking) => view! {
                        <p class="vk-ui-visually-hidden" role="status">"Đang kiểm tra…"</p>
                    }.into_any(),
                    Some(RowAction::Retry) => view! {
                        <div class="vk-saved-row__error"><p role="alert">"Chưa bỏ lưu được. Bài vẫn nằm trong danh sách."</p>
                            <Button variant=ButtonVariant::Text on_press=move |_| list.operate(id.get_value(), false)>"Thử lại"</Button>
                        </div>
                    }.into_any(),
                    Some(RowAction::Uncertain) => view! {
                        <div class="vk-saved-row__error"><p role="alert">"Chưa xác nhận được."</p>
                            <Button variant=ButtonVariant::Text on_press=move |_| list.operate(id.get_value(), true)>"Kiểm tra lại"</Button>
                        </div>
                    }.into_any(),
                    _ => ().into_any(),
                }}
            </div>
        </li>
    }
}
