//! Members directory (`#members-page`): search by `q`, paginate by `next_cursor`, open a member
//! profile by `principal_id`. Back restores the query, loaded pages, scroll position and focus.

use leptos::prelude::*;
use vink_ui::{
    ActionState, Button, ButtonKind, ButtonVariant, ContentRegion, EmptyKind, Heading,
    HeadingLevel, IconName, ListEnd, PanelContent, Problem, ProblemKind, RecoveryAction,
    RecoveryIntent, SearchField, SkeletonShape, Text, TextInput, TextTone, TypeRole,
};

use super::backend::{Member, Moderation, Standing};
use super::fixture::VIEWER_ID;
use super::host::AdminHost;
use super::list::ListState;

fn role_pills(member: &Member) -> Vec<(&'static str, &'static str)> {
    let mut pills = Vec::new();
    match member.moderation() {
        Moderation::Appointed { expires_at: None } => {
            pills.push(("mod", "Moderator · vô hạn"));
        }
        Moderation::Appointed {
            expires_at: Some(_),
        } => {
            pills.push(("mod", "Moderator · có hạn"));
        }
        Moderation::ViaGroup => {
            pills.push(("mod-group", "Moderator (nhóm)"));
        }
        Moderation::None => {}
    }
    if member.admin_seat {
        pills.push(("seat", "Ghế Admin"));
    }
    match member.standing {
        Standing::Active => {}
        Standing::Suspended => pills.push(("warn", "Đang đình chỉ")),
        Standing::Deleted => pills.push(("muted", "Đã xóa")),
    }
    if pills.is_empty() {
        pills.push(("neutral", "Thành viên"));
    }
    pills
}

#[component]
pub fn MembersPage() -> impl IntoView {
    let host = AdminHost::get();

    let input_val = Signal::derive(move || host.list.with(|l| l.input.clone()));
    let region_state = Signal::derive(move || host.list.with(ListState::region));
    let summary_text = Signal::derive(move || host.list.with(ListState::summary));

    let problem = Signal::derive(move || {
        host.list.with(|l| {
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
        let q = host.list.with(|l| l.q().to_string());
        if q.is_empty() {
            PanelContent::empty(
                EmptyKind::FirstUse,
                "Chưa có thành viên nào",
                "Danh sách thành viên hiện đang trống.",
                Vec::new(),
            )
            .ok()
        } else {
            PanelContent::empty(
                EmptyKind::NoResults,
                "Không tìm thấy thành viên khớp",
                format!("Không có tài khoản nào khớp truy vấn “{q}”. Thử xóa bộ lọc hoặc tìm theo @handle."),
                vec![RecoveryAction {
                    intent: RecoveryIntent::ClearFilter,
                    label: "Xóa tìm kiếm".into(),
                }],
            )
            .ok()
        }
    });

    let on_recover = Callback::new(move |intent: RecoveryIntent| match intent {
        RecoveryIntent::Retry => host.retry_list(),
        RecoveryIntent::ClearFilter => host.search(""),
        _ => {}
    });

    let on_input = Callback::new(move |input: TextInput| {
        let cleared = input.value.is_empty()
            && !input.composing
            && host.list.with_untracked(|l| !l.q().is_empty());
        host.list.update(|l| l.input = input.value);
        if cleared {
            host.search("");
        }
    });

    let on_submit = Callback::new(move |value: String| {
        host.search(&value);
    });

    let load_more_state = Signal::derive(move || {
        host.list.with(|l| {
            if l.reading() {
                ActionState::pending("Đang tải thêm")
            } else {
                ActionState::Enabled
            }
        })
    });

    let items = Memo::new(move |_| host.list.with(|l| l.items().to_vec()));
    let has_more = Signal::derive(move || host.list.with(ListState::has_more));
    let loaded = Signal::derive(move || host.list.with(ListState::loaded));

    view! {
        <section id="members-page" class="vkp-adm-page" aria-labelledby="members-heading">
            <header class="vkp-adm-page__header">
                <div id="members-heading" class="vkp-adm-focus-anchor" tabindex="-1">
                    <Heading level=HeadingLevel::H1>"Thành viên"</Heading>
                </div>
                <Text role=TypeRole::Body tone=TextTone::Muted>
                    "Tìm theo tên hiển thị hoặc @handle; mở hồ sơ để xem và thay đổi quyền Moderator hoặc ghế Admin."
                </Text>
            </header>

            <form
                id="members-search"
                class="vkp-adm-search"
                role="search"
                aria-label="Tìm thành viên"
                on:submit=move |ev| {
                    ev.prevent_default();
                    let q = host.list.with_untracked(|l| l.input.clone());
                    host.search(&q);
                }
            >
                <div class="vkp-adm-search__field">
                    <SearchField
                        id="members-q"
                        label="Tìm thành viên"
                        value=input_val
                        on_input=on_input
                        on_submit=on_submit
                        placeholder="Tên hiển thị hoặc @handle…"
                    />
                </div>
                <div class="vkp-adm-search__actions">
                    <Button
                        id="members-search-submit"
                        kind=ButtonKind::Submit
                        variant=ButtonVariant::Tonal
                        leading=IconName::Search
                    >"Tìm"</Button>
                </div>
            </form>

            <p id="members-summary" class="vkp-adm-summary" role="status" aria-live="polite">
                {move || summary_text.get()}
            </p>

            <div id="members-results">
                <ContentRegion
                    state=region_state
                    label="Kết quả danh sách thành viên"
                    problem=problem
                    empty=empty
                    skeleton=SkeletonShape::Text { lines: 5 }
                    heading=HeadingLevel::H2
                    on_recover=on_recover
                >
                    <ul id="members-list" class="vkp-adm-list">
                        <For
                            each=move || items.get()
                            key=|m| m.principal_id.clone()
                            children=move |initial| {
                                let pid = initial.principal_id.clone();
                                let pid_row = pid.clone();
                                let pid_click = pid.clone();
                                let link_id = format!("member-link-{pid}");
                                let href = format!("#admin/member/{pid}");
                                let is_viewer = pid == VIEWER_ID;
                                let row = Memo::new(move |_| {
                                    host.list
                                        .with(|l| {
                                            l.items()
                                                .iter()
                                                .find(|m| m.principal_id == pid_row)
                                                .cloned()
                                        })
                                        .unwrap_or_else(|| initial.clone())
                                });
                                view! {
                                    <li class="vkp-adm-list__item" data-member=pid>
                                        <a
                                            id=link_id
                                            class="vkp-adm-row"
                                            href=href
                                            on:click=move |ev: leptos::ev::MouseEvent| {
                                                if ev.button() == 0
                                                    && !ev.meta_key()
                                                    && !ev.ctrl_key()
                                                    && !ev.shift_key()
                                                    && !ev.alt_key()
                                                {
                                                    ev.prevent_default();
                                                    host.open_profile(&pid_click);
                                                }
                                            }
                                        >
                                            <span class="vkp-adm-row__identity">
                                                <span class="vkp-adm-row__name">
                                                    {move || row.with(|m| m.display_name.clone())}
                                                    {is_viewer.then(|| view! {
                                                        <span class="vkp-adm-self">" · Bạn"</span>
                                                    })}
                                                </span>
                                                <span class="vkp-adm-row__handle">
                                                    {move || row.with(|m| {
                                                        m.handle
                                                            .as_ref()
                                                            .map(|h| format!("@{h}"))
                                                            .unwrap_or_else(|| "Chưa đặt @handle".into())
                                                    })}
                                                </span>
                                            </span>
                                            <span class="vkp-adm-row__badges">
                                                {move || role_pills(&row.get())
                                                    .into_iter()
                                                    .map(|(kind, text)| view! {
                                                        <span class="vkp-adm-pill" data-kind=kind>{text}</span>
                                                    })
                                                    .collect_view()}
                                            </span>
                                        </a>
                                    </li>
                                }
                            }
                        />
                    </ul>

                    <div id="members-more" class="vkp-adm-more">
                        <Show
                            when=move || has_more.get()
                            fallback=move || {
                                view! {
                                    <Show when=move || loaded.get() && !items.with(Vec::is_empty)>
                                        <ListEnd label="Đã hiển thị hết danh sách khớp." />
                                    </Show>
                                }
                            }
                        >
                            <Button
                                id="members-load-more"
                                variant=ButtonVariant::Outlined
                                state=load_more_state
                                on_press=move |_| host.load_more()
                            >"Tải thêm"</Button>
                        </Show>
                    </div>
                </ContentRegion>
            </div>
        </section>
    }
}
