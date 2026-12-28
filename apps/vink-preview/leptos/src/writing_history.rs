//! R9 fixture. Fixed local times and plain text only, no service, persistence or editor bridge.
use leptos::prelude::*;
use vink_patterns::{SaveSlot, SaveSlotState, writing_history::*};
use vink_ui::{
    Button, ButtonVariant, ChoiceOption, Icon, IconName, IconSize, Select, TextArea, TextInput,
};

const TITLE: &str = "Sân ga tháng Mười";
const POEM: &str = "Chuyến tàu đêm đi qua miền gió bấc
Đèn sân ga vàng như một lời chào
Em đứng đó, tay cầm tấm vé cũ
Mà lòng đã lên trước những toa nào.

Anh viết dở một câu về biển
Gió cuốn đi mất chữ cuối cùng
Thôi để lại khoảng trắng trên trang giấy
Cho mùa sau ai đó viết chung.

Sân ga vắng, chuyến cuối vừa đi khỏi
Còn tiếng còi như một dấu chấm than.";

fn samples() -> Vec<Page> {
    use Reason::*;
    [
        (7, "Hôm nay", "21:35", "21:50", BeforeRestore, "12/01/2027"),
        (6, "Hôm nay", "20:10", "20:40", Regular, "12/01/2027"),
        (5, "Hôm nay", "18:15", "18:30", Regular, "12/01/2027"),
        (4, "Hôm nay", "16:02", "16:18", Regular, "12/01/2027"),
        (3, "Hôm qua", "22:10", "22:38", Regular, "11/01/2027"),
        (2, "Hôm qua", "16:30", "16:51", Regular, "11/01/2027"),
        (1, "11/12/2026", "09:45", "10:05", Regular, "10/01/2027"),
    ]
    .into_iter()
    .map(|(key, day, time, captured, reason, expires)| {
        let presentation = match key {
            7 => POEM.replace("Đèn sân ga", "Ánh đèn ga"),
            6 => POEM.to_string(),
            _ => POEM
                .lines()
                .take(key as usize + 2)
                .collect::<Vec<_>>()
                .join("\n"),
        };
        Page {
            row: Row {
                key,
                day: day.into(),
                time: time.into(),
                reason,
            },
            title: TITLE.into(),
            captured: captured.into(),
            expires: expires.into(),
            markdown_source: format!("# {TITLE}\n\n{presentation}"),
            presentation,
        }
    })
    .collect()
}

fn narrow() -> bool {
    #[cfg(feature = "csr")]
    return window()
        .match_media("(width < 760px)")
        .ok()
        .flatten()
        .is_some_and(|m| m.matches());
    #[cfg(not(feature = "csr"))]
    false
}

// Only depth enters session history. Never serialize the selection or the text.
#[derive(Clone, Copy)]
struct Steps {
    depth: RwSignal<i32>,
    narrow: RwSignal<bool>,
}

impl Steps {
    fn go(self, target: i32) {
        let old = self.depth.get_untracked();
        self.depth.set(target);
        #[cfg(feature = "csr")]
        if let Ok(history) = window().history() {
            if target > old {
                let _ = history.push_state_with_url(&target.into(), "", None);
            } else if target < old {
                let _ = history.go_with_delta(target - old);
            }
        }
        #[cfg(not(feature = "csr"))]
        let _ = old;
    }

    #[cfg(feature = "csr")]
    fn listen(self, gate: RwSignal<Gate>) {
        let back = window_event_listener(leptos::ev::popstate, move |event| {
            let old = self.depth.get_untracked();
            if old == 0 {
                return;
            }
            let target = match event.state().as_f64() {
                Some(1.0) => 1,
                Some(2.0) => 2,
                _ => 0,
            };
            self.depth.set(target);
            if gate.get_untracked().locked() && target < old {
                self.go(old);
            }
        });
        let resize = window_event_listener(leptos::ev::resize, move |_| {
            self.narrow.set(narrow());
            if !narrow() && self.depth.get_untracked() == 2 {
                self.go(1);
            }
        });
        on_cleanup(move || {
            back.remove();
            resize.remove();
        });
    }
}

#[component]
pub fn HistorySample() -> impl IntoView {
    let steps = Steps {
        depth: RwSignal::new(0),
        narrow: RwSignal::new(narrow()),
    };
    let open = Memo::new(move |_| steps.depth.get() > 0);
    let detail = Memo::new(move |_| steps.depth.get() == 2);
    let scenario = RwSignal::new("ready".to_string());
    let pages = RwSignal::new(samples());
    let current = RwSignal::new(None);
    let draft = RwSignal::new(format!(
        "# {TITLE}\n\nChuyến tàu khuya đi qua miền gió bấc…"
    ));
    let saved = RwSignal::new(draft.get_untracked());
    let gate = RwSignal::new(Gate::Ready);
    let missing = RwSignal::new(false);
    let status = RwSignal::new(String::new());
    let result = RwSignal::new(String::new());
    let focused = RwSignal::new(false);
    let composing = RwSignal::new(false);
    let waiting = RwSignal::new(false);
    #[cfg(feature = "csr")]
    steps.listen(gate);
    let list = Memo::new(move |_| match scenario.get().as_str() {
        "disabled" | "generation" => HistoryList::Disabled,
        "loading" => HistoryList::Loading,
        "error" => HistoryList::Unavailable,
        _ => HistoryList::Ready(pages.with(|all| all.iter().map(|p| p.row.clone()).collect())),
    });
    let page = Memo::new(move |_| {
        if !open.get() || (steps.narrow.get() && !detail.get()) {
            return None;
        }
        let key = current.get()?;
        let row = list.with(|l| match l {
            HistoryList::Ready(rows) => rows.iter().find(|r| r.key == key).cloned(),
            _ => None,
        })?;
        pages.with(|all| {
            all.iter()
                .find(|p| p.row.key == key)
                .map(|p| Page { row, ..p.clone() })
        })
    });
    let effective = Signal::derive(move || {
        let state = gate.get();
        if state == Gate::Ready && scenario.get() == "same" && current.get() == Some(7) {
            return Gate::Unchanged;
        }
        if state == Gate::Ready
            && page.with(|p| {
                p.as_ref()
                    .is_some_and(|p| saved.with(|text| text == &p.markdown_source))
            })
        {
            Gate::Unchanged
        } else {
            state
        }
    });
    let newest = move || current.set(pages.with_untracked(|all| all.first().map(|p| p.row.key)));
    let show = move || {
        if composing.get_untracked() {
            waiting.set(true);
            return;
        }
        result.set(String::new());
        newest();
        steps.go(1);
    };
    let handle = move |intent| match intent {
        Intent::Close => steps.go(0),
        Intent::List => steps.go(1),
        Intent::Highlight(key) => current.set(Some(key)),
        Intent::Select(key) => {
            current.set(Some(key));
            if steps.narrow.get_untracked() {
                steps.go(2);
            }
        }
        Intent::Resolve => {
            steps.go(0);
            result.set("Đã giữ bản đang viết.".into());
        }
        Intent::Save => {
            gate.set(Gate::Saving);
            set_timeout(
                move || {
                    if gate.try_get_untracked() == Some(Gate::Saving) {
                        saved.set(draft.get_untracked());
                        gate.set(Gate::Ready);
                        missing.set(false);
                        status.set("Đã lưu nháp.".into());
                    }
                },
                std::time::Duration::from_millis(600),
            );
        }
        Intent::Disable | Intent::Enable => {
            if steps.depth.get_untracked() == 2 {
                steps.go(1);
            }
            pages.set(Vec::new());
            current.set(None);
            missing.set(false);
            status.set(String::new());
            scenario.set(
                if intent == Intent::Disable {
                    "disabled"
                } else {
                    "empty"
                }
                .into(),
            );
        }
        Intent::Retry => {
            scenario.set("ready".into());
            newest();
        }
        Intent::Restore(key) => {
            if effective.get_untracked() != Gate::Ready {
                return;
            }
            let Some(p) = page.get_untracked().filter(|p| p.row.key == key) else {
                return;
            };
            let uncertain = scenario.get_untracked() == "uncertain";
            gate.set(if uncertain {
                Gate::Checking
            } else {
                Gate::Restoring
            });
            set_timeout(
                move || {
                    if !gate.try_get_untracked().is_some_and(Gate::locked) {
                        return;
                    }
                    if scenario.get_untracked() == "restore-conflict" {
                        gate.set(Gate::RestoreConflict);
                        return;
                    }
                    let before = saved.get_untracked();
                    pages.update(|all| {
                        let key = all.first().map_or(1, |first| first.row.key + 1);
                        all.insert(
                            0,
                            Page {
                                row: Row {
                                    key,
                                    day: "Hôm nay".into(),
                                    time: "22:00".into(),
                                    reason: Reason::BeforeRestore,
                                },
                                title: TITLE.into(),
                                captured: "22:05".into(),
                                expires: "12/01/2027".into(),
                                presentation: before
                                    .strip_prefix(&format!("# {TITLE}\n\n"))
                                    .unwrap_or(&before)
                                    .into(),
                                markdown_source: before,
                            },
                        );
                    });
                    let text = p.markdown_source;
                    draft.set(text.clone());
                    saved.set(text);
                    gate.set(Gate::Ready);
                    steps.go(0);
                    result.set(format!("Đã khôi phục bản lưu lúc {}.", p.row.time));
                    #[cfg(feature = "csr")]
                    request_animation_frame(move || {
                        use wasm_bindgen::JsCast;
                        if let Some(details) = document().get_element_by_id("editor-save-details") {
                            let _ = details.remove_attribute("open");
                        }
                        if let Some(field) = document()
                            .get_element_by_id("sample-body")
                            .and_then(|e| e.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
                        {
                            let _ = field.focus();
                            let _ = field.set_selection_range(0, 0);
                        }
                    });
                },
                std::time::Duration::from_millis(850),
            );
        }
    };
    let choose = move |value: Option<String>| {
        let Some(value) = value else { return };
        missing.set(value == "missing");
        result.set(
            if value == "missing" {
                "Đã lưu bản nháp, nhưng chưa tạo được mốc lịch sử."
            } else {
                ""
            }
            .into(),
        );
        let mut all = samples();
        match value.as_str() {
            "empty" | "disabled" | "generation" => all.clear(),
            "expired" => {
                all.remove(0);
            }
            _ => {}
        }
        pages.set(all);
        status.set(
            match value.as_str() {
                "expired" => "Bản viết này không còn trong lịch sử.",
                "generation" => "Lịch sử của bài này vừa thay đổi ở nơi khác.",
                _ => "",
            }
            .into(),
        );
        gate.set(match value.as_str() {
            "conflict" => Gate::Conflict,
            "dirty" => Gate::Dirty,

            _ if draft.get_untracked() != saved.get_untracked() => Gate::Dirty,
            _ => Gate::Ready,
        });
        scenario.set(value);
    };
    let options = [
        ("ready", "Đang đọc"),
        ("dirty", "Chưa lưu"),
        ("conflict", "Xung đột"),
        ("disabled", "Đã tắt"),
        ("empty", "Chưa có mốc"),
        ("missing", "Lưu thiếu mốc"),
        ("loading", "Đang tải"),
        ("error", "Lỗi tải"),
        ("expired", "Mốc hết hạn"),
        ("generation", "Tắt ở tab khác"),
        ("same", "Trùng nháp"),
        ("uncertain", "Mất phản hồi"),
        ("restore-conflict", "Xung đột khi khôi phục"),
    ]
    .into_iter()
    .map(|(id, label)| ChoiceOption::new(id, label))
    .collect::<Vec<_>>();
    view! {
        <Select id="history-scenario" label="Lịch sử sáng tác" variant=vink_ui::SelectVariant::Underline options
            value=Signal::derive(move || Some(scenario.get())) on_change=choose />
        <div class="vkp-history-editor" class:vkp-writing-focus=move || focused.get()
            on:compositionstart=move |_| composing.set(true) on:compositionend=move |_| {
            composing.set(false);
            if waiting.get_untracked() { waiting.set(false); show(); }
        }>
            <div class="flex flex-wrap items-center gap-vk-2">
                <Button id="history-focus" variant=ButtonVariant::Text on_press=move |_| focused.update(|v| *v = !*v)>
                    {move || if focused.get() { "Thoát tập trung" } else { "Tập trung" }}
                </Button>
            <SaveSlot status="" state=Signal::derive(move || match gate.get() {
                Gate::Dirty => SaveSlotState::Unsaved,
                Gate::Saving => SaveSlotState::Saving,
                Gate::Conflict | Gate::RestoreConflict => SaveSlotState::Conflict,
                _ => SaveSlotState::Saved,
            }) />
            // Entry proposed in writing-history-layout.md; the product editor has no history yet.
            <details id="editor-save-details" class="vk-editor-tools [min-inline-size:0]">
                <summary aria-label="Chi tiết lưu" title="Chi tiết lưu">
                    <Icon name=IconName::InfoOutline />
                    <Show when=move || missing.get()>
                        <span class="vk-editor-tools__dot" aria-hidden="true"></span>
                    </Show>
                </summary>
                <div class="vk-editor-tools__content p-vk-3">
                    <p id="save-details-status"><strong>"Trạng thái lưu. "</strong>{move || match gate.get() {
                        Gate::Dirty => "Chưa lưu.",
                        Gate::Saving => "Đang lưu…",
                        Gate::Conflict | Gate::RestoreConflict => "Có xung đột.",
                        _ => "Đã lưu.",
                    }}</p>
                    <Show when=move || missing.get()>
                        <p id="save-details-checkpoint-note">
                            <Icon name=IconName::Warning size=IconSize::Small />
                            "Đã lưu bản nháp, nhưng chưa tạo được mốc lịch sử."
                        </p>
                    </Show>
                    <Button id="writing-history-entry" variant=ButtonVariant::Text leading=IconName::History has_popup="dialog"
                        on_press=move |_| show()>"Lịch sử sáng tác"</Button>
                </div>
            </details>
            </div>
            <TextArea id="sample-body" label="Bản nháp" variant=vink_ui::FieldVariant::Underline rows=6 value=draft on_input=move |input: TextInput| {
                draft.set(input.value);
                if !matches!(gate.get_untracked(),Gate::Conflict | Gate::RestoreConflict) { gate.set(Gate::Dirty); }
            } />
        </div>
        <p role="status" class:vk-ui-visually-hidden=move || missing.get()>{move || result.get()}</p>
        <WritingHistory open list current page gate=effective detail_step=detail status on_intent=handle />
    }
}
