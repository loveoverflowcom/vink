//! `/members/:principal_id`: who the member is, their Moderator appointment (`ADM-01@r3`) and
//! their Admin seat, two independent authorities backed by live Staff APIs (#1353).

use leptos::prelude::*;
use leptos_router::hooks::{use_navigate, use_params_map};
use vink_patterns::viewer_calendar_day;
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonVariant, Dialog, DialogRole,
    DismissPolicy, DismissReason, Heading, HeadingLevel, Icon, IconName, IconSize, InlineNotice,
    LinkButton, LoadingView, Radius, RecoveryAction, RecoveryIntent, Space, Stack, Surface,
    SurfaceTone, Text, Tone, TypeRole,
};

use super::state::{
    Action, InFlight, ModeratorOffer, SeatStatus, Seen, SubjectReads, SubjectTicket, WriteTicket,
    begin_subject_read, intent_still_valid, moderation_status, now_unix_seconds, seat_status,
    term_expiry, term_label, terms_after,
};
use super::{MembersStore, browser_back};
use crate::api::{self, Failure};
use crate::ask::{Ask, BOT_HOLDS_NO_ROLE};
use crate::drafts::{Drafts, dialog_key};
use crate::identity::{BotLabel, avatar_image};
use crate::moderation::shared::{AskField, OptionCard, OptionCards};
use crate::pages::PageState;
use crate::reauth::Reauth;
use crate::session::Answer;

#[derive(Clone, Debug, PartialEq, Eq)]
struct CardNotice {
    tone: Tone,
    message: String,
    reconcile: bool,
}

/// One confirmed change, kept while the person signs in again for it.
#[derive(Clone)]
struct PendingWrite {
    target_id: String,
    action: Action,
    ask: Ask,
    reason: String,
    /// The chosen term, for the Admin who signs in again.
    term: Option<&'static str>,
    expires_at: Option<String>,
    seen: Seen,
}

impl PendingWrite {
    /// “Bổ nhiệm Bùi Đăng Khoa làm Moderator, 90 ngày”.
    fn task(&self) -> String {
        match self.term {
            Some(term) => format!("{}, {}", self.ask.task(), term.to_lowercase()),
            None => self.ask.task(),
        }
    }
}

fn standing_label(standing: &str) -> &'static str {
    match standing {
        "active" => "Đang hoạt động",
        "suspended" => "Đang bị đình chỉ",
        "deleted" => "Đã xóa",
        _ => "Chưa đọc được",
    }
}

fn done_message(action: Action) -> &'static str {
    match action {
        Action::Appoint => "Đã bổ nhiệm Moderator.",
        Action::Renew => "Đã đổi thời hạn Moderator.",
        Action::RevokeModerator => "Đã thu hồi quyền Moderator.",
        Action::AddSeat => "Đã cấp ghế Admin.",
        Action::RemoveSeat => "Đã thu hồi ghế Admin.",
    }
}

async fn send_write(write: &PendingWrite) -> Result<(), Failure> {
    let (target, reason) = (write.target_id.as_str(), write.reason.clone());
    match write.action {
        Action::Appoint => api::appoint_moderator(target, reason, write.expires_at.clone())
            .await
            .map(|_| ()),
        Action::Renew => api::renew_moderator(target, reason, write.expires_at.clone())
            .await
            .map(|_| ()),
        Action::RevokeModerator => api::revoke_moderator(target, reason).await,
        Action::AddSeat => api::add_admin_seat(target, reason).await,
        Action::RemoveSeat => api::remove_admin_seat(target, reason, false, None).await,
    }
}

/// What this page read and the one change that may be under way.
#[derive(Clone, Copy)]
struct ProfileDesk {
    store: MembersStore,
    reauth: Reauth,
    drafts: Drafts,
    principal_id: Memo<String>,
    profile: RwSignal<Option<api::Member>>,
    missing: RwSignal<bool>,
    loading: RwSignal<bool>,
    load_error: RwSignal<Option<String>>,
    mod_notice: RwSignal<Option<CardNotice>>,
    seat_notice: RwSignal<Option<CardNotice>>,
    in_flight: RwSignal<InFlight>,
    dialog: RwSignal<Option<(Action, Ask)>>,
    term: RwSignal<Option<String>>,
    dialog_error: RwSignal<Option<String>>,
    /// The authority changed before the confirmed action could be applied.
    overtaken: RwSignal<Option<(&'static str, String)>>,
    reads: StoredValue<SubjectReads>,
}

impl ProfileDesk {
    fn new(principal_id: Memo<String>) -> Self {
        Self {
            store: MembersStore::get(),
            reauth: Reauth::get(),
            drafts: Drafts::get(),
            principal_id,
            profile: RwSignal::new(None),
            missing: RwSignal::new(false),
            loading: RwSignal::new(false),
            load_error: RwSignal::new(None),
            mod_notice: RwSignal::new(None),
            seat_notice: RwSignal::new(None),
            in_flight: RwSignal::new(InFlight::default()),
            dialog: RwSignal::new(None),
            term: RwSignal::new(None),
            dialog_error: RwSignal::new(None),
            overtaken: RwSignal::new(None),
            reads: StoredValue::new(SubjectReads::new(Default::default())),
        }
    }

    fn busy(self) -> Signal<bool> {
        Signal::derive(move || self.in_flight.with(InFlight::busy))
    }

    fn action_state(self) -> Signal<ActionState> {
        Signal::derive(move || {
            if self.in_flight.with(InFlight::busy) {
                ActionState::pending("Đang lưu")
            } else {
                ActionState::Enabled
            }
        })
    }

    fn notice(self, action: Action) -> RwSignal<Option<CardNotice>> {
        if action.is_moderator() {
            self.mod_notice
        } else {
            self.seat_notice
        }
    }

    fn place(principal_id: &str) -> String {
        format!("/members/{principal_id}")
    }

    /// Another member, or the same one opened again: nothing of the previous visit applies.
    fn show(self, pid: String) {
        self.dialog.set(None);
        self.dialog_error.set(None);
        self.overtaken.set(None);
        self.mod_notice.set(None);
        self.seat_notice.set(None);
        self.load_error.set(None);
        self.missing.set(false);
        self.in_flight.update(InFlight::clear);
        let store = self.store;
        let cached = store
            .profile_cache
            .with_untracked(|c| c.as_ref().filter(|m| m.principal_id == pid).cloned())
            .or_else(|| {
                store
                    .list
                    .with_untracked(|l| l.items().iter().find(|m| m.principal_id == pid).cloned())
            });
        if let Some(member) = &cached {
            self.name_groups(member);
        }
        self.profile.set(cached);
        self.reload();
    }

    fn name_groups(self, member: &api::Member) {
        if !member.group_ids.is_empty() {
            self.store.ensure_groups();
        }
    }

    /// Only the newest read for this page's principal and Staff session may commit; a page left
    /// during an await answers `false` instead of touching disposed signals.
    fn read_current(self, ticket: &SubjectTicket) -> bool {
        self.reads
            .try_with_value(|r| r.accepts(ticket))
            .unwrap_or(false)
            && self.store.session.scope().as_deref() == Some(ticket.scope.0.as_str())
            && self.principal_id.try_get_untracked().as_deref() == Some(ticket.scope.1.as_str())
    }

    fn reload(self) {
        if self.profile.is_disposed() {
            return;
        }
        let pid = self.principal_id.get_untracked();
        let store = self.store;
        let Some(scope) = store.session.scope().filter(|_| !pid.is_empty()) else {
            return;
        };
        let Some(ticket) = self
            .reads
            .try_update_value(|r| begin_subject_read(r, &scope, &pid))
            .flatten()
        else {
            return;
        };
        self.loading.set(true);
        self.load_error.set(None);
        leptos::task::spawn_local(async move {
            let member = api::find_member_by_id(&pid).await;
            if !self.read_current(&ticket) {
                return;
            }
            match member {
                Ok(Some(member)) => {
                    self.missing.set(false);
                    self.commit(member);
                }
                Ok(None) => {
                    // Keep the reading position when the loading heading is replaced.
                    // A late answer must leave focus alone if the user has moved on.
                    #[cfg(target_arch = "wasm32")]
                    if document()
                        .active_element()
                        .is_some_and(|el| el.id() == "profile-heading")
                    {
                        crate::focus_target("profile-heading");
                    }
                    self.profile.set(None);
                    self.missing.set(true);
                }
                Err(err) if err.ends_session() => return store.session.refused(&err),
                Err(err) => self.load_error.set(Some(err.message())),
            }
            let seats = api::list_admin_seats().await;
            if !self.read_current(&ticket) {
                return;
            }
            self.reads.update_value(|r| {
                r.finish(&ticket);
            });
            match seats {
                Ok(seats) => store.seats.set(Some(seats)),
                Err(err) if err.ends_session() => return store.session.refused(&err),
                Err(_) => {}
            }
            self.loading.set(false);
        });
    }

    fn commit(self, member: api::Member) {
        self.store.sync_member(&member);
        self.name_groups(&member);
        if self.principal_id.get_untracked() == member.principal_id {
            self.profile.set(Some(member));
        }
    }

    fn ask(self, action: Action, ask: Ask) {
        if self.in_flight.with_untracked(InFlight::busy) {
            return;
        }
        self.dialog_error.set(None);
        if action.has_term() {
            // A first appointment has no end unless one is chosen; one that had an end keeps one.
            let had_end = self.profile.with_untracked(|p| {
                p.as_ref()
                    .is_some_and(|m| m.appointment_expires_at.is_some())
            });
            let offered: Vec<_> = self.terms().into_iter().map(|term| term.key).collect();
            let wanted = if had_end { "90d" } else { "indefinite" };
            // A term too short to extend this one is not offered; the next longer one is.
            let term = [wanted, "365d", "indefinite"]
                .into_iter()
                .find(|key| offered.contains(key))
                .map(str::to_owned);
            self.term.set(term);
        }
        self.dialog.set(Some((action, ask)));
    }

    fn terms(self) -> Vec<OptionCard> {
        let current = self
            .profile
            .with_untracked(|p| p.as_ref().and_then(|m| m.appointment_expires_at.clone()));
        terms_after(current.as_deref(), now_unix_seconds())
            .map(|(key, label)| OptionCard {
                key,
                label,
                detail: "",
            })
            .collect()
    }

    fn submit(self, reason: String) {
        let Some((action, ask)) = self.dialog.get_untracked() else {
            return;
        };
        let Some((seen, bot)) = self
            .profile
            .with_untracked(|p| p.as_ref().map(|m| (Seen::of(m), m.is_bot())))
        else {
            return;
        };
        // The dialog may have opened on a row read before the App named the account's kind.
        if bot {
            self.dialog.set(None);
            self.overtaken.set(ask.refused_for_bot());
            return;
        }
        let term = self.term.get_untracked().filter(|_| action.has_term());
        let write = PendingWrite {
            target_id: self.principal_id.get_untracked(),
            action,
            ask,
            reason,
            term: term.as_deref().and_then(term_label),
            expires_at: term
                .as_deref()
                .and_then(|term| term_expiry(term, now_unix_seconds())),
            seen,
        };
        self.dialog_error.set(None);
        self.send(write, false);
    }

    /// Sends one write. `replay` marks the single resend after a second sign-in: it reads the
    /// member and the seats first and sends nothing when the authority changed meanwhile.
    fn send(self, write: PendingWrite, replay: bool) {
        let store = self.store;
        let Some(scope) = store.session.scope() else {
            return;
        };
        let mut ticket = None;
        self.in_flight
            .update(|gate| ticket = gate.begin(&write.target_id, write.action));
        let Some(ticket) = ticket else {
            return;
        };
        self.notice(write.action).set(None);
        let left =
            move || self.profile.is_disposed() || store.session.scope().as_ref() != Some(&scope);
        leptos::task::spawn_local(async move {
            if replay {
                let member = api::find_member_by_id(&write.target_id).await;
                let seats = api::list_admin_seats().await;
                if left() {
                    return;
                }
                match (member, seats) {
                    (Ok(Some(member)), Ok(seats)) => {
                        let valid = intent_still_valid(write.action, &write.seen, &member, &seats);
                        let bot = member.is_bot();
                        store.seats.set(Some(seats));
                        self.commit(member);
                        if !valid {
                            if self.finish(&ticket) {
                                self.overtaken.set(if bot {
                                    write.ask.refused_for_bot()
                                } else {
                                    write.ask.overtaken()
                                });
                            }
                            return;
                        }
                    }
                    (Ok(None), _) => {
                        return self
                            .settle(&ticket, write, Err(Failure::NotFound), false)
                            .await;
                    }
                    (Err(err), _) | (_, Err(err)) => {
                        // Nothing was sent, so the failure of these reads leaves no doubt.
                        if !self.finish(&ticket) {
                            return;
                        }
                        if err.ends_session() {
                            store.session.refused(&err);
                        } else {
                            self.warn(write.action, Tone::Error, err.message(), false);
                        }
                        return;
                    }
                }
            }
            let reply = send_write(&write).await;
            if left() {
                return;
            }
            self.settle(&ticket, write, reply, !replay).await;
        });
    }

    fn finish(self, ticket: &WriteTicket) -> bool {
        let mut open = false;
        self.in_flight.update(|gate| open = gate.finish(ticket));
        open
    }

    fn warn(self, action: Action, tone: Tone, message: String, reconcile: bool) {
        self.notice(action).set(Some(CardNotice {
            tone,
            message,
            reconcile,
        }));
    }

    async fn settle(
        self,
        ticket: &WriteTicket,
        write: PendingWrite,
        reply: Result<(), Failure>,
        first: bool,
    ) {
        if !self.finish(ticket) {
            return;
        }
        match reply {
            Ok(()) => {
                self.drafts.forget_dialogs(&Self::place(&write.target_id));
                self.dialog.set(None);
                self.applied(write).await;
            }
            Err(Failure::Reauthenticate) if first => {
                self.dialog.set(None);
                self.reauth.request(
                    &write.task(),
                    write.ask.act(),
                    Callback::new(move |_| self.send(write.clone(), true)),
                );
            }
            Err(err) if err.ends_session() => {
                self.dialog.set(None);
                self.store.session.refused(&err);
            }
            Err(err) if err.write_outcome_uncertain() => {
                self.dialog.set(None);
                self.warn(
                    write.action,
                    Tone::Warning,
                    "Chưa rõ thay đổi đã được lưu chưa.".into(),
                    true,
                );
            }
            Err(Failure::BotRoleForbidden) => {
                self.dialog.set(None);
                self.overtaken.set(write.ask.refused_for_bot());
                self.reload();
            }
            Err(err) if err.is_state_conflict() => {
                self.dialog.set(None);
                self.overtaken.set(write.ask.overtaken());
                self.reload();
            }
            // The dialog is still open on a first attempt and keeps the typed reason.
            Err(err) if first => self.dialog_error.set(Some(err.message())),
            Err(err) => self.warn(write.action, Tone::Error, err.message(), false),
        }
    }

    /// The App committed the write: show the member and the seats as they are now.
    async fn applied(self, write: PendingWrite) {
        let session = self.store.session;
        let own_seat = write.action == Action::RemoveSeat
            && session.principal().as_deref() == Some(write.target_id.as_str());
        if own_seat {
            match session.confirm_session_after_seat_change(false).await {
                Ok(Answer::Active { .. }) => self.reload(),
                Ok(Answer::Ineligible | Answer::Anonymous) => {}
                Err(err) if !self.profile.is_disposed() => {
                    self.warn(write.action, Tone::Warning, err.message(), true);
                }
                Err(_) => {}
            }
            return;
        }
        let Some(scope) = session.scope() else {
            return;
        };
        let member = api::find_member_by_id(&write.target_id).await;
        let seats = api::list_admin_seats().await;
        if self.profile.is_disposed() || session.scope().as_ref() != Some(&scope) {
            return;
        }
        if let Some(err) = [member.as_ref().err(), seats.as_ref().err()]
            .into_iter()
            .flatten()
            .find(|err| err.ends_session())
        {
            session.refused(err);
            return;
        }
        if let Ok(seats) = seats {
            self.store.seats.set(Some(seats));
        }
        // Saved, but the page still shows what was there before.
        let unread = !matches!(member, Ok(Some(_)));
        if let Ok(Some(member)) = member {
            self.commit(member);
        }
        if self.principal_id.get_untracked() == write.target_id {
            self.warn(
                write.action,
                Tone::Success,
                done_message(write.action).into(),
                unread,
            );
        }
    }
}

#[component]
pub fn ProfilePage() -> impl IntoView {
    let params = use_params_map();
    let principal_id =
        Memo::new(move |_| params.with(|p| p.get("principal_id").unwrap_or_default()));
    let desk = ProfileDesk::new(principal_id);
    let store = desk.store;
    let navigate = StoredValue::new_local(use_navigate());
    Effect::new(move |_| desk.show(principal_id.get()));

    let go_back_to_list = move |_| {
        if store.can_history_back.get_untracked() && browser_back() {
            return;
        }
        navigate.with_value(|nav| nav("/members", Default::default()));
    };
    let open_last_seat = Callback::new(move |_: ()| {
        let path = format!("/members/{}/last-seat", principal_id.get_untracked());
        navigate.with_value(|nav| nav(&path, Default::default()));
    });

    view! {
        <section id="profile-page" class="vk-admin-page" aria-labelledby="profile-heading">
            <div id="profile-back" class="vk-admin-backbar">
                <crate::BackToList id="profile-back-btn" href="/members" label="Thành viên" on_back=go_back_to_list />
            </div>

            {move || desk.load_error.get().map(|message| view! {
                <InlineNotice
                    tone=Tone::Error
                    message
                    action=RecoveryAction {
                        intent: RecoveryIntent::Retry,
                        label: "Thử lại".into(),
                    }
                    on_recover=move |_| desk.reload()
                />
            })}

            {move || match desk.profile.get() {
                Some(member) => view! { <Profile desk member open_last_seat /> }.into_any(),
                None if desk.missing.get() => view! {
                    <PageState icon=IconName::Search title="Không tìm thấy thành viên này" title_id="profile-heading">
                        <LinkButton variant=ButtonVariant::Tonal leading=IconName::ArrowBack href="/members">
                            "Về Thành viên"
                        </LinkButton>
                    </PageState>
                }.into_any(),
                None => view! {
                    <div id="profile-heading" class="vk-admin-focus-anchor" tabindex="-1">
                        <Heading level=HeadingLevel::H1 id="admin-page-title">"Hồ sơ thành viên"</Heading>
                    </div>
                    {desk.loading.get().then(|| view! {
                        <div class="vk-admin-loading" role="status">
                            <LoadingView />
                            <span class="vk-ui-visually-hidden">"Đang đọc hồ sơ thành viên…"</span>
                        </div>
                    })}
                }.into_any(),
            }}

            <ActionDialog desk />
            <OvertakenDialog desk />
        </section>
    }
}

#[component]
fn Profile(desk: ProfileDesk, member: api::Member, open_last_seat: Callback<()>) -> impl IntoView {
    let store = desk.store;
    let name = member.display_name.clone();
    let is_self = store.session.principal().as_deref() == Some(member.principal_id.as_str());
    let moderation = moderation_status(&member, now_unix_seconds());
    // A bot holds no role, so none of the three role cards is drawn, not even locked (#1293 D7).
    let bot = member.is_bot();
    let groups = member.group_ids.clone();
    // A deleted account has no seat to give; one it still held would stay visible.
    let seat_card = member.standing != "deleted" || member.admin_seat;
    let seat = {
        let member = member.clone();
        Memo::new(move |_| seat_status(&member, store.seats.with(|s| s.as_ref().map(Vec::len))))
    };
    let deleted = member.standing == "deleted";
    let state = desk.action_state();
    let offer = {
        let name = name.clone();
        let only = moderation.offers().len() == 1;
        move |offer: ModeratorOffer| {
            let command = StoredValue::new(offer.command(&name));
            let state = if command.with_value(Option::is_none) {
                Signal::stored(ActionState::disabled(
                    "Muốn đặt hạn, hãy thu hồi rồi bổ nhiệm lại.",
                ))
            } else {
                state
            };
            view! {
                <Button
                    id=offer.id()
                    accessible_label=Signal::stored(match offer {
                        ModeratorOffer::Appoint | ModeratorOffer::AppointAgain => format!("{} {name} làm Moderator", offer.label()),
                        ModeratorOffer::Renew => format!("Gia hạn quyền Moderator của {name}"),
                        ModeratorOffer::Revoke | ModeratorOffer::SetTerm => format!("{} Moderator của {name}", offer.label()),
                    })
                    variant=offer.variant(only)
                    has_popup="dialog"
                    state
                    on_press=move |_| if let Some((action, ask)) = command.get_value() {
                        desk.ask(action, ask);
                    }
                >{offer.label()}</Button>
            }
        }
    };
    let seat_name = StoredValue::new(name.clone());

    view! {
        <header class="vk-admin-profile-head">
            <span class="vk-admin-profile-head__avatar">
                <Avatar
                    name=name.clone()
                    identity_key=member.principal_id.clone()
                    image=Signal::stored(avatar_image(member.avatar.as_ref()))
                    size=AvatarSize::Reader
                    kind=AvatarKind::Account
                    decorative=true
                />
            </span>
            <div class="vk-admin-profile-head__text">
                <div
                    id="profile-heading"
                    class="vk-admin-focus-anchor"
                    class:vk-admin-profile-head__name=bot
                    tabindex="-1"
                    role=bot.then_some("group")
                    aria-labelledby=bot.then_some("admin-page-title profile-bot-label")
                    aria-describedby=bot.then_some("profile-bot-notice")
                >
                    <Heading level=HeadingLevel::H1 id="admin-page-title">
                        {name}
                        {is_self.then_some(" (Bạn)")}
                    </Heading>
                    {bot.then(|| view! { " "<BotLabel profile=true /> })}
                </div>
                {
                    let email = crate::identity::email_display(
                        &member.standing,
                        member.email_status,
                        member.verified_email.as_deref(),
                    );
                    let email_state = email.state_attr();
                    let email_text = email.text().to_owned();
                    let copy_email = email.verified().map(str::to_owned);
                    view! {
                        <div id="profile-email-row" class="vk-admin-copy-row">
                            <span id="profile-email" class="vk-admin-profile-email" data-email-state=email_state>
                                {email_text}
                            </span>
                            {copy_email.map(|addr| {
                                let label = format!("Sao chép email {addr}");
                                view! {
                                    <crate::identity::CopyButton
                                        id="profile-copy-email"
                                        value=addr
                                        label="Sao chép"
                                        accessible_label=label
                                    />
                                }
                            })}
                        </div>
                    }
                }
                <p class="vk-admin-person__handle vk-admin-profile-head__facts">
                    <span id="profile-handle">
                        {member.handle.as_ref().map_or_else(|| "Chưa có địa chỉ".to_owned(), |h| format!("@{h}"))}
                    </span>
                    // A bot states it on its account card.
                    {(!bot).then(|| view! {
                        <span id="profile-standing" data-standing=member.standing.clone()>{standing_label(&member.standing)}</span>
                    })}
                </p>
            </div>
        </header>

        {bot.then(|| view! {
            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                <section id="profile-account" aria-labelledby="profile-account-title">
                    <Stack gap=Space::S3>
                        <Heading level=HeadingLevel::H2 id="profile-account-title">"Tài khoản"</Heading>
                        <dl id="profile-facts" class="vk-admin-pairs">
                            <div>
                                <dt>"Loại tài khoản"</dt>
                                <dd id="profile-kind">"Bot"</dd>
                            </div>
                            <div>
                                <dt>"Trạng thái"</dt>
                                <dd id="profile-standing" data-standing=member.standing.clone()>{standing_label(&member.standing)}</dd>
                            </div>
                        </dl>
                        <Text role=TypeRole::Body id="profile-bot-notice">{BOT_HOLDS_NO_ROLE}</Text>
                    </Stack>
                </section>
            </Surface>
        })}

        {(!bot).then(|| view! {
            <div class="vk-admin-profile-grid">
                <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                    <section id="profile-moderator" aria-labelledby="profile-moderator-title">
                        <Stack gap=Space::S3>
                            <div class="vk-admin-card-title">
                                <Heading level=HeadingLevel::H2 id="profile-moderator-title">"Quyền Moderator"</Heading>
                                <StatusChip id="moderator-status" state=moderation.key() chip=moderation.chip()
                                    line=moderation.line(viewer_calendar_day) />
                            </div>
                            <NoticeSlot id="moderator-notice" notice=desk.mod_notice desk />
                            <div class="vk-admin-actions">
                                {moderation.offers().iter().map(|o| offer(*o)).collect_view()}
                            </div>
                        </Stack>
                    </section>
                </Surface>

                {seat_card.then(|| view! {
                    <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                        <section id="profile-seat" aria-labelledby="profile-seat-title">
                            <Stack gap=Space::S3>
                                <div class="vk-admin-card-title">
                                    <Heading level=HeadingLevel::H2 id="profile-seat-title">"Ghế Admin"</Heading>
                                    {move || {
                                        let seat = seat.get();
                                        view! { <StatusChip id="seat-status" state=seat.key() chip=seat.chip() line=seat.line().to_owned() /> }
                                    }}
                                </div>
                                <NoticeSlot id="seat-notice" notice=desk.seat_notice desk />
                                <div class="vk-admin-actions">
                                    {move || match seat.get() {
                                        SeatStatus::None if deleted => ().into_any(),
                                        SeatStatus::None => view! {
                                            <Button id="action-add-seat" variant=ButtonVariant::Tonal has_popup="dialog" state
                                                accessible_label=Signal::stored(format!("Cấp ghế Admin cho {}", seat_name.get_value()))
                                                on_press=move |_| desk.ask(Action::AddSeat, Ask::AddSeat(seat_name.get_value()))
                                            >"Cấp ghế"</Button>
                                        }.into_any(),
                                        SeatStatus::Held => view! {
                                            <Button id="action-remove-seat" variant=ButtonVariant::Tonal has_popup="dialog" state
                                                accessible_label=Signal::stored(format!("Thu hồi ghế Admin của {}", seat_name.get_value()))
                                                on_press=move |_| desk.ask(Action::RemoveSeat, Ask::RemoveSeat {
                                                    name: seat_name.get_value(),
                                                    own: is_self,
                                                })
                                            >"Thu hồi ghế"</Button>
                                        }.into_any(),
                                        // Only its holder can give up the last seat, in its own flow.
                                        SeatStatus::Only if is_self => view! {
                                            <Button id="action-last-seat" variant=ButtonVariant::Tonal state
                                                accessible_label=Signal::stored(format!("Thu hồi ghế cuối của {}", seat_name.get_value()))
                                                on_press=move |_| open_last_seat.run(())
                                            >"Thu hồi ghế cuối"</Button>
                                        }.into_any(),
                                        SeatStatus::Only => ().into_any(),
                                    }}
                                </div>
                            </Stack>
                        </section>
                    </Surface>
                })}
            </div>
        })}

        {(!bot && !groups.is_empty()).then(|| view! {
            <Surface tone=SurfaceTone::Low padding=Space::S6 radius=Radius::Lg>
                <section id="moderator-groups" aria-labelledby="profile-groups-title">
                    <Stack gap=Space::S3>
                        <Heading level=HeadingLevel::H2 id="profile-groups-title">"Nhóm"</Heading>
                        <ul class="vk-admin-names" aria-labelledby="profile-groups-title">
                            {move || groups.iter().map(|id| view! { <li>{store.group_name(id)}</li> }).collect_view()}
                        </ul>
                    </Stack>
                </section>
            </Surface>
        })}

        <crate::identity::ReferenceBlock id="profile-reference" list_id="profile-reference-list">
            <crate::identity::ReferenceRow
                term="Mã thành viên"
                value_id="profile-principal-id"
                copy_id="profile-copy-id"
                value=member.principal_id.clone()
            />
        </crate::identity::ReferenceBlock>
    }
}

/// The state of one authority: words first, tone and icon only repeat them.
#[component]
fn StatusChip(
    id: &'static str,
    state: &'static str,
    chip: (&'static str, Option<IconName>),
    line: String,
) -> impl IntoView {
    let (tone, icon) = chip;
    view! {
        <p class="vk-admin-pill" id=id data-state=state data-kind=tone>
            {icon.map(|name| view! { <Icon name size=IconSize::Small /> })}
            <span>{line}</span>
        </p>
    }
}

/// The result of the last change on this card, read out when it arrives.
#[component]
fn NoticeSlot(
    id: &'static str,
    notice: RwSignal<Option<CardNotice>>,
    desk: ProfileDesk,
) -> impl IntoView {
    view! {
        <div id=id role="status" aria-live="polite">
            {move || notice.get().map(|n| if n.reconcile {
                view! {
                    <InlineNotice
                        tone=n.tone
                        message=n.message
                        action=RecoveryAction {
                            intent: RecoveryIntent::Reconcile,
                            label: "Đọc lại hồ sơ".into(),
                        }
                        on_recover=move |_| {
                            notice.set(None);
                            desk.reload();
                        }
                    />
                }.into_any()
            } else {
                view! { <InlineNotice tone=n.tone message=n.message /> }.into_any()
            })}
        </div>
    }
}

#[component]
fn ActionDialog(desk: ProfileDesk) -> impl IntoView {
    let dialog = desk.dialog;
    let busy = desk.busy();
    let ask = Memo::new(move |_| dialog.with(|d| d.as_ref().map(|(_, ask)| ask.clone())));
    let field = Memo::new(move |_| ask.with(|ask| ask.as_ref().and_then(Ask::field)));
    let has_term = Memo::new(move |_| {
        dialog.with(|d| d.as_ref().is_some_and(|(action, _)| action.has_term()))
    });
    let text = RwSignal::new(String::new());
    let error = RwSignal::new(None::<String>);
    let draft = Signal::derive(move || {
        let place = ProfileDesk::place(&desk.principal_id.get());
        ask.with(|ask| ask.as_ref().map(|ask| dialog_key(&place, ask)))
    });
    desk.drafts.keep(draft, text);

    let close = move || {
        if let Some(key) = draft.get_untracked() {
            desk.drafts.forget(&key);
        }
        error.set(None);
        desk.dialog_error.set(None);
        dialog.set(None);
    };
    let confirm = move || {
        let Some(field) = field.get_untracked() else {
            return;
        };
        let raw = text.get_untracked();
        if let Some(message) = field.error(&raw) {
            error.set(Some(message));
            return;
        }
        error.set(None);
        desk.submit(raw.trim().to_owned());
    };

    view! {
        <Dialog
            id="member-action-dialog"
            open=Signal::derive(move || dialog.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::title)).unwrap_or_default())
            context=Signal::derive(move || ask.with(|ask| ask.as_ref().map(Ask::consequence)).unwrap_or_default())
            dismiss=DismissPolicy::EscapeOnly
            block_dismiss=busy
            on_dismiss=move |_: DismissReason| close()
            actions=move || view! {
                <Button
                    id="member-action-cancel"
                    variant=ButtonVariant::Tonal
                    state=Signal::derive(move || if busy.get() {
                        ActionState::disabled("Đang gửi")
                    } else {
                        ActionState::Enabled
                    })
                    on_press=move |_| if !busy.get_untracked() { close() }
                >"Hủy"</Button>
                <Button
                    id="member-action-confirm"
                    variant=Signal::derive(move || if ask.with(|ask| ask.as_ref().is_some_and(Ask::danger)) {
                        ButtonVariant::Danger
                    } else {
                        ButtonVariant::Filled
                    })
                    state=desk.action_state()
                    on_press=move |_| if !busy.get_untracked() { confirm() }
                >{move || ask.with(|ask| ask.as_ref().map(Ask::confirm))}</Button>
            }
        >
            <Stack gap=Space::S4>
                {move || desk.dialog_error.get().map(|message| view! {
                    <InlineNotice tone=Tone::Error message />
                })}
                {move || has_term.get().then(|| view! {
                    <OptionCards
                        id="member-action-term"
                        legend="Thời hạn"
                        inline=true
                        options=desk.terms()
                        value=desk.term
                        disabled=busy
                        on_change=Callback::new(move |picked: &'static str| desk.term.set(Some(picked.to_owned())))
                    />
                })}
                {move || field.get().map(|field| view! {
                    <AskField id="member-action-reason" field text error />
                })}
            </Stack>
        </Dialog>
    }
}

/// “Chưa bổ nhiệm được”: nothing was written, and the profile behind already shows the change.
#[component]
fn OvertakenDialog(desk: ProfileDesk) -> impl IntoView {
    let overtaken = desk.overtaken;
    let close = move || {
        overtaken.set(None);
        crate::focus_target("profile-heading");
    };
    view! {
        <Dialog
            id="member-overtaken"
            open=Signal::derive(move || overtaken.with(Option::is_some))
            role=DialogRole::AlertDialog
            title=Signal::derive(move || overtaken.with(|o| o.as_ref().map(|(title, _)| (*title).to_owned())).unwrap_or_default())
            dismiss=DismissPolicy::EscapeOnly
            on_dismiss=move |_: DismissReason| close()
            actions=move || view! {
                <Button id="member-overtaken-view" variant=ButtonVariant::Filled
                    on_press=move |_| close()>"Xem hồ sơ"</Button>
            }
        >
            <Text role=TypeRole::Body>
                {move || overtaken.with(|o| o.as_ref().map(|(_, sentence)| sentence.clone()))}
            </Text>
        </Dialog>
    }
}
