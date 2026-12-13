//! Private writing history. The host supplies localized metadata separately from the one
//! authorized document. Keys are opaque, local to one list, never rendered or persisted.
use leptos::prelude::*;
use vink_ui::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    Regular,
    BeforeRestore,
    BeforeFormatChange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub key: u64,
    pub day: String,
    pub time: String,
    pub reason: Reason,
    pub different_format: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryList {
    Loading,
    Disabled,
    Unavailable,
    Ready(Vec<Row>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub row: Row,
    pub captured: String,
    pub expires: String,
    pub title: String,
    /// Safe text, never HTML. Preserve paragraph and stanza breaks.
    pub presentation: String,
    pub markdown_source: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    Ready,
    Unchanged,
    Dirty,
    Saving,
    Conflict,
    RestoreConflict,
    Restoring,
    Checking,
}

impl Gate {
    pub fn locked(self) -> bool {
        matches!(self, Self::Restoring | Self::Checking)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Close,
    List,
    Highlight(u64),
    Select(u64),
    Enable,
    Disable,
    Retry,
    Save,
    Resolve,
    Restore(u64),
}

/// Move focus after the new step has mounted, never outside a still-open dialog.
fn focus(selector: &'static str) {
    #[cfg(target_arch = "wasm32")]
    request_animation_frame(move || {
        use leptos::wasm_bindgen::JsCast;
        if let Ok(Some(target)) =
            document().query_selector(&format!("#writing-history[open] {selector}"))
            && let Ok(el) = target.dyn_into::<leptos::web_sys::HtmlElement>()
        {
            let _ = el.focus();
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = selector;
}

const CURRENT: &str = "#history-list [aria-current=true]";

#[component]
fn Timeline(
    rows: Vec<Row>,
    selected: Memo<Option<u64>>,
    locked: Memo<bool>,
    on_select: Callback<Intent>,
) -> impl IntoView {
    let mut day = String::new();
    let keys = StoredValue::new(rows.iter().map(|row| row.key).collect::<Vec<_>>());
    let items = rows.into_iter().enumerate().map(|(index, row)| {
        let heading = (day != row.day).then(|| {
            day.clone_from(&row.day);
            view! { <h3>{row.day}</h3> }
        });
        let key = row.key;
        let reason = match row.reason {
            Reason::Regular => None,
            Reason::BeforeRestore => Some("Trước khi khôi phục"),
            Reason::BeforeFormatChange => Some("Trước khi đổi định dạng"),
        };
        let arrow = move |e: leptos::ev::KeyboardEvent| {
            if locked.get_untracked() || e.is_composing() { return; }
            let next = match e.key().as_str() {
                "ArrowUp" => index.saturating_sub(1),
                "ArrowDown" => index + 1,
                _ => return,
            };
            e.prevent_default();
            if let Some(key) = keys.with_value(|keys| keys.get(next).copied()) {
                on_select.run(Intent::Highlight(key));
                focus(CURRENT);
            }
        };
        view! {
            {heading}
            <button type="button" disabled=move || locked.get()
                aria-current=move || (selected.get()==Some(key)).then_some("true")
                on:click=move |_| on_select.run(Intent::Select(key)) on:keydown=arrow>
                <span>{row.time}</span>
                <span>{reason}{(reason.is_some() && row.different_format.is_some()).then_some(" · ")}{row.different_format}</span>
            </button>
        }
    }).collect_view();
    view! {
        <nav id="history-list" aria-label="Các mốc">
            <div class="vk-history-items">{items}</div>
            <details id="history-list-note">
                <summary>"Giữ tối đa 30 ngày"</summary>
                <p>"Mốc có thể mất sớm hơn. Vink giữ 12 mốc thường gần nhất, mốc thường đầu mỗi ngày (UTC) và 5 mốc an toàn gần nhất."</p>
            </details>
        </nav>
    }
}

#[component]
fn Reader(page: Page, detail: Signal<bool>) -> impl IntoView {
    let raw = RwSignal::new(false);
    let label = format!("Nội dung bản lưu lúc {}", page.row.time);
    let when = format!(
        "Lưu {} {} · Tạo mốc {} · Giữ tối đa đến {}",
        page.row.time,
        page.row.day.to_lowercase(),
        page.captured,
        page.expires
    );
    let source_has_title = page.markdown_source.as_deref().is_some_and(|source| {
        source
            .lines()
            .next()
            .and_then(|line| line.strip_prefix("# "))
            == Some(page.title.as_str())
    });
    let modes = page.markdown_source.is_some().then(|| view! {
        <div id="history-reader-mode" role="group" aria-label="Cách đọc Markdown">
            <button type="button" aria-pressed=move || (!raw.get()).to_string() aria-label=move || detail.get().then_some("Đọc bản trình bày")
                on:click=move |_| raw.set(false)>{move || if detail.get() { "Đọc" } else { "Bản trình bày" }}</button>
            <button type="button" aria-pressed=move || raw.get().to_string() aria-label=move || if detail.get() { "Gốc, nguyên văn Markdown" } else { "Nguyên văn Markdown" }
                on:click=move |_| raw.set(true)>{move || if detail.get() { "Gốc" } else { "Nguyên văn" }}</button>
        </div>
    });
    view! {
        <section id="history-reader" aria-labelledby="history-reader-title">
            <div id="history-reader-meta" tabindex="-1">
                <h3 id="history-reader-title" class:vk-ui-visually-hidden=move || detail.get() && source_has_title && raw.get()>{page.title}</h3>
                <p class="vk-history-when">{when}</p>
                <details id="history-date">
                    <summary>{page.row.day}<Icon name=IconName::ExpandMore size=IconSize::Small /></summary>
                    <p>{format!("Tạo mốc {} · Giữ tối đa đến {}", page.captured, page.expires)}</p>
                </details>
                {page.row.different_format.map(|format| view! {
                    <p class="vk-history-warning"><Icon name=IconName::Warning size=IconSize::Small />
                        {format!("Khôi phục sẽ đổi định dạng nháp sang {format}.")}
                    </p>
                })}
                {modes}
            </div>
            <div id="history-reader-text" role="region" tabindex="0" aria-label=label>
                {move || if raw.get() { page.markdown_source.clone().unwrap_or_default() } else { page.presentation.clone() }}
            </div>
        </section>
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Confirmation {
    Restore(u64),
    Disable,
}

#[component]
fn Footer(
    gate: Signal<Gate>,
    selected: Memo<Option<u64>>,
    format_change: Memo<Option<String>>,
    confirm: RwSignal<Option<Confirmation>>,
    cancel: Callback<()>,
    send: Callback<Intent>,
) -> impl IntoView {
    move || {
        let state = gate.get();
        let key = selected.get();
        if state.locked() {
            let status = if state == Gate::Checking {
                "Đang kiểm tra lại bản nháp…"
            } else {
                "Đang khôi phục…"
            };
            return view! { <div id="history-footer-pending" role="status" tabindex="-1">{status}</div> }.into_any();
        }
        if let Some(choice) = confirm.get() {
            let (id, question, explanation, label, intent) = match choice {
                Confirmation::Disable => (
                    "history-footer-disable",
                    "Xóa lịch sử của bài này?".to_string(),
                    " Bản nháp và các bản đã gửi vẫn giữ nguyên.",
                    "Tắt và xóa lịch sử",
                    Intent::Disable,
                ),
                Confirmation::Restore(k) if key == Some(k) && state == Gate::Ready => (
                    "history-footer-confirm",
                    format_change.get().map_or_else(
                        || "Khôi phục bản này?".to_string(),
                        |format| format!("Khôi phục sang {format}?"),
                    ),
                    " Nháp cũ được giữ. Thẻ và bản đăng không đổi.",
                    "Khôi phục",
                    Intent::Restore(k),
                ),
                Confirmation::Restore(_) => return ().into_any(),
            };
            return view! {
                <div id=id class="vk-history-confirm" role="group" aria-labelledby="history-question">
                    <p id="history-question" tabindex="0"><strong>{question}</strong>{explanation}</p>
                    <Button id="history-cancel" variant=ButtonVariant::Text on_press=move |_| cancel.run(())>"Hủy"</Button>
                    <Button id="history-accept" on_press=move |_| {
                        if confirm.get_untracked() != Some(choice) { return; }
                        confirm.set(None);
                        send.run(intent);
                    }>{label}</Button>
                </div>
            }.into_any();
        }
        let Some(k) = key else { return ().into_any() };
        let (note, action) = match state {
            Gate::Ready => {
                return view! {
                    <div id="history-footer-restore">
                        {format_change.get().map(|format| view! {
                            <span class="vk-history-format"><Icon name=IconName::Warning size=IconSize::Small />
                                {format!("Đổi sang {format}")}
                            </span>
                        })}
                        <Button id="history-restore" on_press=move |_| {
                            confirm.set(Some(Confirmation::Restore(k)));
                            focus("#history-cancel");
                        }>"Khôi phục"<span class="vk-history-suffix">" bản này"</span></Button>
                    </div>
                }
                .into_any();
            }
            Gate::Unchanged => ("Trùng với bản nháp hiện tại.", None),
            Gate::Dirty | Gate::Saving => ("Cần lưu nháp trước.", Some(("Lưu", Intent::Save))),
            Gate::Conflict => (
                "Bản nháp đã thay đổi ở nơi khác.",
                Some(("Xử lý xung đột", Intent::Resolve)),
            ),
            Gate::RestoreConflict => (
                "Nháp đã thay đổi ở nơi khác. Chưa khôi phục.",
                Some(("Xử lý xung đột", Intent::Resolve)),
            ),
            Gate::Restoring | Gate::Checking => unreachable!(),
        };
        let disabled = ActionState::Disabled { reason: None };
        view! {
            <div id="history-footer-restore">
                <p id="history-reason">{action.map(|_| view! { <Icon name=IconName::Warning size=IconSize::Small /> })}{note}</p>
                {action.map(|(label,intent)| view! {
                    <Button id="history-unblock" state=if state==Gate::Saving { ActionState::pending("Đang lưu…") } else { ActionState::Enabled }
                        on_press=move |_| send.run(intent)>{label}</Button>
                })}
                <Button id="history-restore" described_by="history-reason" state=disabled>"Khôi phục"<span class="vk-history-suffix">" bản này"</span></Button>
            </div>
        }.into_any()
    }
}

/// Render only while open. The host owns the browser history stack, draft guards and all I/O.
/// A narrow host supplies a page only after a selection, and keeps its key on return to the list.
#[component]
pub fn WritingHistory(
    #[prop(into)] open: Signal<bool>,
    #[prop(into)] list: Signal<HistoryList>,
    #[prop(into)] current: Signal<Option<u64>>,
    #[prop(into)] page: Signal<Option<Page>>,
    #[prop(into)] gate: Signal<Gate>,
    #[prop(into)] detail_step: Signal<bool>,
    #[prop(into)] status: Signal<String>,
    #[prop(into)] on_intent: Callback<Intent>,
) -> impl IntoView {
    let locked = Memo::new(move |_| gate.get().locked());
    let selected = Memo::new(move |_| page.with(|p| p.as_ref().map(|p| p.row.key)));
    let format_change = Memo::new(move |_| page.with(|p| p.as_ref()?.row.different_format.clone()));
    let enabled =
        Memo::new(move |_| open.get() && list.with(|l| matches!(l, HistoryList::Ready(_))));
    let confirm = RwSignal::new(None);
    let send = Callback::new(move |intent: Intent| {
        if !locked.get_untracked() && open.get_untracked() {
            if let Intent::Restore(k) = intent
                && (selected.get_untracked() != Some(k) || gate.get_untracked() != Gate::Ready)
            {
                return;
            }
            on_intent.run(intent);
            if matches!(intent, Intent::Enable | Intent::Disable | Intent::Retry) {
                focus(".vk-ui-dialog__title");
            }
        }
    });
    let cancel = Callback::new(move |_| {
        let previous = confirm.get_untracked();
        confirm.set(None);
        focus(if previous == Some(Confirmation::Disable) {
            "#history-options-trigger"
        } else {
            "#history-restore"
        });
    });
    let dismiss = move |_| {
        if confirm.get_untracked().is_some() {
            cancel.run(());
        } else {
            send.run(Intent::Close);
        }
    };
    Effect::new(move |_| {
        let stale = matches!(confirm.get(), Some(Confirmation::Restore(k))
            if selected.get() != Some(k) || gate.get() != Gate::Ready);
        if (!enabled.get() || stale) && confirm.get().is_some() {
            confirm.set(None);
        }
    });
    Effect::new(move |previous: Option<(bool, bool, bool)>| {
        let now = (open.get(), detail_step.get(), locked.get());
        if now.0 {
            if now.2 {
                focus("#history-footer-pending");
            } else if now.1 {
                focus("#history-reader-meta");
            } else if previous.is_some_and(|(_, detail, _)| detail)
                || selected.get_untracked().is_some()
            {
                focus(CURRENT);
            }
        }
        now
    });
    view! {
        <Dialog kind=DialogKind::Large id="writing-history" title="Lịch sử sáng tác"
            open focus_title=true block_dismiss=locked on_dismiss=dismiss
            header_action=move || view! {
                <div id="history-header">
                    <Show when=move || detail_step.get() && !locked.get()>
                        <IconButton id="history-back" icon=IconName::ArrowBack label="Về danh sách mốc"
                            on_press=move |_| { confirm.set(None); send.run(Intent::List); } />
                        <strong id="history-time"><span class="vk-ui-visually-hidden">"Lưu lúc "</span>{move || page.with(|p| p.as_ref().map(|p| p.row.time.clone()))}</strong>
                    </Show>
                    <Show when=move || enabled.get() && !locked.get()>
                        <Menu id="history-options" label="Tùy chọn lịch sử"
                            items=vec![MenuItem::new("disable", "Tắt lịch sử sáng tác", ()).danger()]
                            on_select=move |_| {
                                confirm.set(Some(Confirmation::Disable));
                                focus("#history-cancel");
                            } />
                    </Show>
                    <IconButton id="history-close" icon=IconName::Close label="Đóng"
                        state=Signal::derive(move || if locked.get() { ActionState::Disabled { reason: None } } else { ActionState::Enabled })
                        on_press=move |_| send.run(Intent::Close) />
                </div>
            }>
            <Show when=move || open.get()>
                <div id="history-body" data-detail=move || detail_step.get().to_string()>
                    {move || match list.get() {
                        HistoryList::Loading => view! { <p role="status">"Đang tải lịch sử…"</p> }.into_any(),
                        HistoryList::Unavailable => view! {
                            <div><p>"Chưa tải được lịch sử."</p><Button on_press=move |_| send.run(Intent::Retry)>"Thử lại"</Button></div>
                        }.into_any(),
                        HistoryList::Disabled => view! {
                            <div id="history-enable">
                                <h3>"Giữ lại những bản viết trước"</h3>
                                <p>"Máy chủ giữ bản nháp cũ tối đa 30 ngày. Chỉ bạn xem được. Tắt sẽ xóa lịch sử bài này."</p>
                                <Button on_press=move |_| send.run(Intent::Enable)>"Bật lịch sử sáng tác"</Button>
                            </div>
                        }.into_any(),
                        HistoryList::Ready(rows) if rows.is_empty() => view! {
                            <div><h3>"Chưa có bản lưu trước"</h3></div>
                        }.into_any(),
                        HistoryList::Ready(rows) => view! {
                            <Timeline rows selected=Memo::new(move |_| current.get()) locked on_select=Callback::new(move |intent| {
                                confirm.set(None);
                                send.run(intent);
                            }) />
                            {move || page.get().map(|p| view! {
                                <Reader page=p detail=detail_step />
                            })}
                        }.into_any(),
                    }}
                </div>
                <Footer gate selected format_change confirm cancel send />
                <div id="history-status" role="status" aria-live="polite">{move || status.get()}</div>
            </Show>
        </Dialog>
    }
}
