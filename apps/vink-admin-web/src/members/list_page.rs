//! `/members`: server-backed member directory search & cursor pagination.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Avatar, AvatarKind, AvatarSize, Button, ButtonKind, ButtonVariant, ContentRegion,
    EmptyKind, Heading, HeadingLevel, Icon, IconName, ListEnd, PanelContent, Problem, ProblemKind,
    RecoveryAction, RecoveryIntent, SearchBar, SkeletonShape, TextInput,
};

use super::MembersStore;
use super::state::{ListState, ModerationStatus, moderation_status, now_unix_seconds};
use crate::api;
use crate::identity::{BotLabel, avatar_image};

fn role_pills(member: &api::Member) -> Vec<(&'static str, &'static str)> {
    let mut pills = Vec::new();
    match moderation_status(member, now_unix_seconds()) {
        ModerationStatus::Indefinite => pills.push(("mod", "Moderator · vô hạn")),
        ModerationStatus::Until(_) => pills.push(("mod", "Moderator · có hạn")),
        ModerationStatus::Expired(_) => pills.push(("muted", "Moderator · hết hạn")),
        ModerationStatus::Suspended | ModerationStatus::None | ModerationStatus::Deleted => {}
    }
    if member.admin_seat {
        pills.push(("seat", "Ghế Admin"));
    }
    match member.standing.as_str() {
        "active" => {}
        "suspended" if member.is_bot() => pills.push(("warn", "Đang bị đình chỉ")),
        "suspended" => pills.push(("warn", "Đang đình chỉ")),
        "deleted" => pills.push(("muted", "Đã xóa")),
        _ => {}
    }
    // R2 01/12: a member without a role shows no pill.
    pills
}

#[component]
pub fn MembersPage() -> impl IntoView {
    let store = MembersStore::get();

    if !store.list.with_untracked(|l| l.loaded() || l.reading()) {
        let q = store.list.with_untracked(|l| l.q().to_string());
        store.search(&q);
    }

    let input_val = Signal::derive(move || store.list.with(|l| l.input.clone()));
    let region_state = Signal::derive(move || store.list.with(ListState::region));
    let summary_text = Signal::derive(move || store.list.with(ListState::summary));

    let problem = Signal::derive(move || {
        store.list.with(|l| {
            let kind = l.failed()?;
            let mut p = match kind {
                ProblemKind::Network => Problem::new(
                    kind,
                    "Chưa tải được danh sách thành viên",
                    "Không kết nối được tới máy chủ. Các hàng đã tải trước đó (nếu có) vẫn được giữ.",
                ),
                other => Problem::fallback(other),
            };
            if kind.allows(RecoveryIntent::Retry)
                && let Ok(with_retry) = p.clone().with_action(RecoveryIntent::Retry, "Thử lại")
            {
                p = with_retry;
            }
            Some(p)
        })
    });

    let empty = Signal::derive(move || {
        let q = store.list.with(|l| l.q().to_string());
        if q.is_empty() {
            PanelContent::empty(
                EmptyKind::FirstUse,
                "Chưa có thành viên nào",
                "",
                Vec::new(),
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không tìm thấy thành viên",
                format!("Không có ai khớp “{q}”."),
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa tìm kiếm".into(),
                }],
            )
            .ok()
        }
    });

    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => store.retry_list(),
        RecoveryIntent::ClearFilter => store.search(""),
        _ => {}
    });

    let on_input = Callback::new(move |input: TextInput| {
        let cleared = input.value.is_empty()
            && !input.composing
            && store.list.with_untracked(|l| !l.q().is_empty());
        store.list.update(|l| l.input = input.value);
        if cleared {
            store.search("");
        }
    });

    let on_submit = Callback::new(move |value: String| {
        store.search(&value);
    });

    let load_more_state = Signal::derive(move || {
        store.list.with(|l| {
            if l.reading() {
                ActionState::pending("Đang tải thêm")
            } else {
                ActionState::Enabled
            }
        })
    });

    let items = Memo::new(move |_| store.list.with(|l| l.items().to_vec()));
    let has_more = Signal::derive(move || store.list.with(ListState::has_more));
    let loaded = Signal::derive(move || store.list.with(ListState::loaded));

    view! {
        <section id="members-page" class="vk-admin-page" aria-labelledby="members-heading">
            <header class="vk-admin-page__header">
                <div id="members-heading" class="vk-admin-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1 id="admin-page-title">"Thành viên"</Heading>
                </div>
            </header>

            <form
                id="members-search"
                class="vk-admin-search"
                role="search"
                aria-label="Tìm thành viên"
                on:submit=move |ev| {
                    ev.prevent_default();
                    let q = store.list.with_untracked(|l| l.input.clone());
                    store.search(&q);
                }
            >
                <div class="vk-admin-search__field">
                    <SearchBar
                        id="members-q"
                        label="Tìm thành viên"
                        value=input_val
                        on_input=on_input
                        on_submit=on_submit
                        clear_available=Signal::derive(move || store.list.with(|l| !l.q().is_empty() || !l.input.is_empty()))
                        clear_id="members-q-clear"
                        placeholder="Tên, email hoặc @địa chỉ…"
                        compact_placeholder="Tên, email, @địa chỉ…"
                    />
                </div>
                <div class="vk-admin-search__actions">
                    <Button
                        id="members-search-submit"
                        kind=ButtonKind::Submit
                        variant=ButtonVariant::Tonal
                    >"Tìm"</Button>
                </div>
            </form>

            // The rows, the end of the list and the empty panel already say this on screen.
            <p id="members-summary" class="vk-ui-visually-hidden" role="status" aria-live="polite">
                {move || crate::has_list_rows(region_state).then(|| summary_text.get())}
            </p>

            <div id="members-results">
                <ContentRegion
                    state=region_state
                    label="Kết quả danh sách thành viên"
                    problem=problem
                    empty=empty
                    first_use_icon=Some(IconName::Group)
                    skeleton=SkeletonShape::Byline
                    rows=SkeletonShape::Byline.list_rows()
                    indicator_visible=crate::waiting_rows_visible(region_state)
                    heading=HeadingLevel::H2
                    on_recover=on_recover
                >
                    <ul id="members-list" class="vk-admin-list">
                        <For
                            each=move || items.get()
                            key=|m| m.principal_id.clone()
                            children=move |initial| {
                                let pid = initial.principal_id.clone();
                                let pid_row = pid.clone();
                                let link_id = format!("member-link-{pid}");
                                let href = format!("/members/{pid}");
                                let is_viewer = store.session.principal().as_deref() == Some(pid.as_str());
                                let row = Memo::new(move |_| {
                                    store
                                        .list
                                        .with(|l| {
                                            l.items()
                                                .iter()
                                                .find(|m| m.principal_id == pid_row)
                                                .cloned()
                                        })
                                        .unwrap_or_else(|| initial.clone())
                                });
                                view! {
                                    <li class="vk-admin-list__item" data-member=pid>
                                        <a
                                            id=link_id
                                            class="vk-admin-row vk-admin-row--member"
                                            class:vk-admin-row--bot=move || row.with(api::Member::is_bot)
                                            href=href
                                            on:click=move |_| {
                                                let member = row.get_untracked();
                                                store.record_open_profile(&member);
                                            }
                                        >
                                            {move || row.with(|m| view! {
                                                <Avatar
                                                    name=m.display_name.clone()
                                                    identity_key=m.principal_id.clone()
                                                    image=Signal::stored(avatar_image(m.avatar.as_ref()))
                                                    size=AvatarSize::Reader
                                                    kind=AvatarKind::Account
                                                    decorative=true
                                                />
                                            })}
                                            <span class="vk-admin-row__body">
                                            <span class="vk-admin-row__identity">
                                                <span class="vk-admin-row__name">
                                                    {move || row.with(|m| m.display_name.clone())}
                                                    {is_viewer.then(|| view! {
                                                        <span class="vk-admin-self">" · Bạn"</span>
                                                    })}
                                                    // The space keeps the name and “Bot” apart in the link's name.
                                                    {move || row.with(api::Member::is_bot).then(|| view! { " "<BotLabel /> })}
                                                </span>
                                                <span
                                                    class="vk-admin-row__email"
                                                    data-email-state=move || row.with(|m| {
                                                        crate::identity::email_display(
                                                            &m.standing,
                                                            m.email_status,
                                                            m.verified_email.as_deref(),
                                                        )
                                                        .state_attr()
                                                    })
                                                >
                                                    {move || row.with(|m| {
                                                        crate::identity::email_display(
                                                            &m.standing,
                                                            m.email_status,
                                                            m.verified_email.as_deref(),
                                                        )
                                                        .text()
                                                        .to_owned()
                                                    })}
                                                </span>
                                                <span class="vk-admin-row__handle">
                                                    {move || row.with(|m| {
                                                        m.handle
                                                            .as_ref()
                                                            .map(|h| format!("@{h}"))
                                                            .unwrap_or_else(|| "Chưa có địa chỉ".into())
                                                    })}
                                                </span>
                                            </span>
                                            <span class="vk-admin-row__badges">
                                                {move || role_pills(&row.get())
                                                    .into_iter()
                                                    .map(|(kind, text)| view! {
                                                        <span class="vk-admin-pill" data-kind=kind>{text}</span>
                                                    })
                                                    .collect_view()}
                                            </span>
                                            </span>
                                            <span class="vk-admin-row__chevron" aria-hidden="true">
                                                <Icon name=IconName::ExpandMore />
                                            </span>
                                        </a>
                                    </li>
                                }
                            }
                        />
                    </ul>

                    <div id="members-more" class="vk-admin-more">
                        <Show
                            when=move || has_more.get()
                            fallback=move || {
                                view! {
                                    <Show when=move || loaded.get() && !items.with(Vec::is_empty)>
                                        <ListEnd label="Đã hết danh sách" />
                                    </Show>
                                }
                            }
                        >
                            <Button
                                id="members-load-more"
                                variant=ButtonVariant::Tonal
                                state=load_more_state
                                on_press=move |_| store.load_more()
                            >"Tải thêm"</Button>
                        </Show>
                    </div>
                </ContentRegion>
            </div>
        </section>
    }
}
