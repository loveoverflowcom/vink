//! Work tags (TAG-PR-05): a controlled selector for one form and a few themes, and a removable
//! chip. Facts come in, intents go out. The host owns the catalog reads, suggestion requests,
//! versions, saving and every limit the server decides; nothing here fetches, stores or saves.

use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, ChoiceOption, FieldMode, FilterChip, Icon, IconButton, IconName,
    IconSize, Select, SelectVariant, Text, TextField, TextInput, TextTone, TypeRole,
};

/// The most themes a work carries in the current contract; the host still enforces it.
pub const THEME_LIMIT: usize = 3;

/// A catalog tag reduced to what a person reads. `retired` marks a tag already on the work that
/// can no longer be added; `problem` is the server's refusal for this tag, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagFacts {
    pub id: String,
    pub label: String,
    pub description: Option<String>,
    pub retired: bool,
    pub successor: Option<TagLink>,
    pub problem: Option<String>,
}

impl TagFacts {
    pub fn active(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            description: None,
            retired: false,
            successor: None,
            problem: None,
        }
    }
}

/// Another tag named by ID and label (a curator's successor hint).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagLink {
    pub id: String,
    pub label: String,
}

/// One candidate for the typed query; `via_alias` is the other name that matched.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagOption {
    pub tag: TagFacts,
    pub via_alias: Option<String>,
    /// The label cut into `(text, matched)` spans for emphasis; empty when nothing is marked.
    pub spans: Vec<(String, bool)>,
}

impl TagOption {
    pub fn plain(tag: TagFacts) -> Self {
        Self {
            tag,
            via_alias: None,
            spans: Vec::new(),
        }
    }
}

/// Candidates for the current query, as the host's request owner knows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum TagOptions {
    /// Blank query.
    #[default]
    Idle,
    Loading,
    /// Answer to exactly the current query; empty means no match.
    Ready(Vec<TagOption>),
    /// The query was refused (e.g. no letter or digit, too long).
    Invalid,
    Unavailable,
}

/// The catalog the host loaded for choosing a form and browsing themes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CatalogFacts {
    #[default]
    Loading,
    Ready {
        forms: Vec<TagFacts>,
        themes: Vec<TagFacts>,
        /// More active tags exist than were listed; search still finds them.
        truncated: bool,
    },
    Unavailable,
}

/// What the open list shows for the words in the field.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Shown {
    /// A sentence above the rows, or instead of them.
    note: Option<String>,
    rows: Vec<TagOption>,
    /// The rows answer the query, so the first one is ready for Enter. A list offered because
    /// nothing matched is only for browsing: Enter must not guess.
    matched: bool,
    /// The answer to newer words is on its way: the rows stay in place, and only a pointer, which
    /// names its row, may still choose one.
    stale: bool,
    /// The lookup itself failed.
    retry: bool,
}

impl Shown {
    fn of(
        previous: Option<&Self>,
        options: &TagOptions,
        catalog: &CatalogFacts,
        chosen: &[TagFacts],
        query: &str,
    ) -> Self {
        let query = query.trim();
        if query.is_empty() {
            return Self::default();
        }
        let free = |tag: &TagFacts| !chosen.iter().any(|c| c.id == tag.id);
        let browse = |lead: String, retry: bool| {
            let (rows, truncated) = match catalog {
                CatalogFacts::Ready {
                    themes, truncated, ..
                } => (
                    themes
                        .iter()
                        .filter(|tag| free(tag))
                        .cloned()
                        .map(TagOption::plain)
                        .collect::<Vec<_>>(),
                    *truncated,
                ),
                _ => (Vec::new(), false),
            };
            let note = match (rows.is_empty(), truncated) {
                (true, _) => lead,
                (false, true) => format!("{lead} Một số chủ đề đang có:"),
                (false, false) => format!("{lead} Các chủ đề đang có:"),
            };
            Self {
                note: Some(note),
                rows,
                retry,
                ..Self::default()
            }
        };
        match options {
            TagOptions::Idle | TagOptions::Loading => match previous {
                Some(previous) if !previous.rows.is_empty() => Self {
                    stale: true,
                    ..previous.clone()
                },
                _ => Self {
                    note: Some("Đang tìm chủ đề…".into()),
                    ..Self::default()
                },
            },
            TagOptions::Ready(found) if found.is_empty() => {
                browse(format!("Không có “{query}”."), false)
            }
            TagOptions::Ready(found) => {
                let rows = found
                    .iter()
                    .filter(|option| free(&option.tag))
                    .cloned()
                    .collect::<Vec<_>>();
                Self {
                    note: rows
                        .is_empty()
                        .then(|| format!("Đã chọn chủ đề khớp “{query}”.")),
                    matched: !rows.is_empty(),
                    rows,
                    ..Self::default()
                }
            }
            TagOptions::Invalid => Self {
                note: Some("Gõ chữ hoặc số để tìm, tối đa 40 ký tự.".into()),
                ..Self::default()
            },
            TagOptions::Unavailable => browse("Chưa tìm được chủ đề.".into(), true),
        }
    }

    /// The row Enter chooses: where the arrows went, else the first match.
    fn active(&self, moved: Option<usize>) -> Option<usize> {
        if self.stale {
            return None;
        }
        moved
            .filter(|row| *row < self.rows.len())
            .or(self.matched.then_some(0))
    }

    /// ↓ and ↑ stop at the ends; an unmarked list starts at its first row.
    fn step(&self, active: Option<usize>, down: bool) -> Option<usize> {
        let last = self.rows.len().checked_sub(1)?;
        match (active, down) {
            _ if self.stale => None,
            (None, true) => Some(0),
            (None, false) => None,
            (Some(row), true) => Some((row + 1).min(last)),
            (Some(row), false) => Some(row.saturating_sub(1)),
        }
    }

    /// The same facts in words for a screen reader; the marked row is read by the field itself.
    fn status(&self) -> String {
        if self.stale {
            return String::new();
        }
        match (&self.note, self.rows.len()) {
            (Some(note), 0) => note.clone(),
            (Some(note), rows) => format!("{note} {rows} chủ đề, bấm phím xuống để chọn."),
            (None, 0) => String::new(),
            (None, rows) => format!("{rows} gợi ý."),
        }
    }
}

fn note_text(tag: &TagFacts) -> Option<String> {
    match (&tag.problem, tag.retired, &tag.successor) {
        (Some(problem), _, _) => Some(problem.clone()),
        (None, true, Some(successor)) => Some(format!(
            "Thẻ này đã ngừng dùng. Ban biên tập gợi ý “{}”.",
            successor.label
        )),
        (None, true, None) => Some("Thẻ này đã ngừng dùng.".into()),
        (None, false, _) => None,
    }
}

/// A selected tag: its label, a written retired/problem state (never colour alone) and a
/// remove action with its own name. `on_replace` offers the curator's successor when there is
/// one. The remove button's id is `{id}-remove`, so a host can return focus to it.
#[component]
pub fn TagChip(
    #[prop(into)] id: String,
    tag: TagFacts,
    /// Accessible name of the remove action, e.g. “Bỏ chủ đề Ký ức”.
    #[prop(into)]
    remove_label: String,
    #[prop(optional, into)] on_remove: Option<Callback<()>>,
    #[prop(optional, into)] on_replace: Option<Callback<String>>,
) -> impl IntoView {
    let note = note_text(&tag);
    let note_id = format!("{id}-note");
    let status = if tag.problem.is_some() {
        "problem"
    } else if tag.retired {
        "retired"
    } else {
        "active"
    };
    let replace = tag
        .successor
        .clone()
        .zip(on_replace)
        .filter(|_| tag.retired || tag.problem.is_some());
    view! {
        <span class="vk-tag-chip inline-grid gap-vk-1 [min-inline-size:0] [max-inline-size:100%]" data-status=status id=id.clone()>
            <span class="vk-tag-chip__body inline-flex flex-wrap items-center [min-inline-size:0] ps-vk-3">
                <span class="vk-tag-chip__label [min-inline-size:0] wrap-anywhere">{tag.label.clone()}</span>
                {tag.retired.then(|| view! { <span class="vk-tag-chip__badge">"Đã ngừng dùng"</span> })}
                {on_remove.map(|remove| {
                    let button = format!("{id}-remove");
                    if note.is_some() {
                        view! { <IconButton icon=IconName::Close label=remove_label id=button
                            described_by=note_id.clone() on_press=move |_| remove.run(()) /> }
                        .into_any()
                    } else {
                        view! { <IconButton icon=IconName::Close label=remove_label id=button
                            on_press=move |_| remove.run(()) /> }
                        .into_any()
                    }
                })}
            </span>
            {note.map(|text| view! {
                <span class="vk-tag-chip__note flex items-start gap-vk-1 [max-inline-size:var(--vk-measure)] wrap-anywhere" id=note_id.clone()>
                    <Icon name=if tag.problem.is_some() { IconName::Error } else { IconName::Info } size=IconSize::Small />
                    <span>{text}</span>
                </span>
            })}
            {replace.map(|(successor, replace)| {
                let target = successor.id.clone();
                view! {
                    <span class="vk-tag-chip__replace flex">
                        <Button variant=ButtonVariant::Text id=format!("{id}-replace")
                            on_press=move |_| replace.run(target.clone())>
                            {format!("Thay bằng “{}”", successor.label)}
                        </Button>
                    </span>
                }
            })}
        </span>
    }
}

/// Focuses the element with `id`, if it is still in the document.
fn focus_id(id: &str) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::wasm_bindgen::JsCast;
        if let Some(element) = document()
            .get_element_by_id(id)
            .and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok())
        {
            return element.focus().is_ok();
        }
    }
    let _ = id;
    false
}

const TAG_GROUP_CLASS: &str = "vk-tag-group grid gap-vk-2 [min-inline-size:0] m-0 p-0 [border:0]";
const TAG_LEGEND_CLASS: &str = "vk-tag-group__legend p-0 [margin-block-end:var(--vk-space-1)]";
const TAG_HELP_CLASS: &str = "vk-tag-group__help m-0 wrap-anywhere";
const TAG_CHIPS_CLASS: &str = "vk-tag-chips flex flex-wrap items-start gap-vk-2 [min-inline-size:0] m-0 p-0 [list-style:none]";
/// The author's form and themes for one work.
///
/// Anatomy (LayoutSpec `#tag-selector`): the form of the work, then one “Chủ đề” field that is its
/// own search (#1435). Typing opens a list under the field; nothing is listed before that. Focus
/// stays in the field: ↑/↓ move the marked row, Enter adds it, Escape drops the words being
/// looked up and only then belongs to the surrounding panel. The first match is marked; a list
/// shown because nothing matched is not, so Enter never guesses. While an input method composes
/// the host may look the words up, but no key chooses. Chosen themes are chips under the field.
/// Every use has this one keyboard and composition path; `compact` only changes the form choice.
#[component]
pub fn TagSelector(
    /// Prefix of every element id inside.
    #[prop(into)]
    id: String,
    /// Editor options: a native form select instead of single-choice chips.
    #[prop(optional)]
    compact: bool,
    #[prop(into)] form: Signal<Option<TagFacts>>,
    #[prop(into)] themes: Signal<Vec<TagFacts>>,
    #[prop(into)] catalog: Signal<CatalogFacts>,
    /// The raw query, exactly as typed (composition included).
    #[prop(into)]
    query: Signal<String>,
    #[prop(into)] options: Signal<TagOptions>,
    #[prop(into)] on_form: Callback<Option<String>>,
    #[prop(into)] on_add_theme: Callback<String>,
    #[prop(into)] on_remove_theme: Callback<String>,
    #[prop(into)] on_replace_theme: Callback<(String, String)>,
    #[prop(into)] on_query: Callback<TextInput>,
    #[prop(optional, into)] on_retry_catalog: Option<Callback<()>>,
) -> impl IntoView {
    let input = NodeRef::<leptos::html::Input>::new();
    let query_id = format!("{id}-query");
    let has_form = move || {
        !compact
            || form.with(Option::is_some)
            || catalog.with(
                |state| !matches!(state, CatalogFacts::Ready { forms, .. } if forms.is_empty()),
            )
    };
    let status_id = format!("{id}-status");
    let options_id = format!("{id}-options");
    let limit_id = format!("{id}-limit");
    let full = Memo::new(move |_| themes.with(|t| t.len() >= THEME_LIMIT));
    let focus_query = move || {
        #[cfg(target_arch = "wasm32")]
        if let Some(input) = input.get_untracked() {
            let options = leptos::web_sys::FocusOptions::new();
            options.set_prevent_scroll(true);
            let _ = input.focus_with_options(&options);
        }
    };
    // Where the arrows went since the last edit, and what the last choice did.
    let moved = RwSignal::new(None::<usize>);
    let focused = RwSignal::new(false);
    let composing = StoredValue::new(false);
    let announced = RwSignal::new(String::new());
    let shown = Memo::new(move |previous: Option<&Shown>| {
        options.with(|options| {
            catalog.with(|catalog| {
                themes.with(|themes| {
                    query.with(|query| Shown::of(previous, options, catalog, themes, query))
                })
            })
        })
    });
    let open =
        Memo::new(move |_| focused.get() && !full.get() && !query.with(|q| q.trim().is_empty()));
    let active = Memo::new(move |_| {
        moved
            .with(|moved| shown.with(|shown| shown.active(*moved)))
            .filter(|_| open.get())
    });
    let ask = move |value: String, now_composing: bool| {
        composing.set_value(now_composing);
        moved.set(None);
        announced.set(String::new());
        on_query.run(TextInput {
            value,
            composing: now_composing,
        });
    };
    let add = move |tag: TagFacts| {
        // A tap can land in the middle of a syllable. Leaving the field ends the composition, so
        // the input method cannot write its text back into the field that is cleared next.
        if composing.get_value() {
            #[cfg(target_arch = "wasm32")]
            if let Some(input) = input.get_untracked() {
                let _ = input.blur();
            }
            composing.set_value(false);
        }
        on_add_theme.run(tag.id.clone());
        moved.set(None);
        let count = themes.with_untracked(|t| t.iter().any(|t| t.id == tag.id).then_some(t.len()));
        if let Some(count) = count {
            announced.set(format!(
                "Đã thêm {}. {count}/{THEME_LIMIT} chủ đề.",
                tag.label
            ));
        }
        focus_query();
    };

    // Retired or unlisted current form: kept as a chip, since its own choice chip is gone.
    let form_chip = {
        let id = id.clone();
        move || {
            let current = form.get()?;
            let listed = catalog.with(|c| match c {
                CatalogFacts::Ready { forms, .. } => forms.iter().any(|f| f.id == current.id),
                _ => false,
            });
            (current.retired || current.problem.is_some() || !listed).then(|| {
                let label = format!("Bỏ dạng bài {}", current.label);
                view! {
                    <TagChip id=format!("{id}-form-current") tag=current remove_label=label
                        on_remove=move |_| on_form.run(None)
                        on_replace=move |successor: String| on_form.run(Some(successor)) />
                }
            })
        }
    };
    let form_choices = {
        let id = id.clone();
        move || {
            match catalog.get() {
            CatalogFacts::Loading => view! {
                <Text role=TypeRole::Caption tone=TextTone::Muted>"Đang tải danh mục…"</Text>
            }
            .into_any(),
            CatalogFacts::Unavailable if compact => view! {
                <p class=TAG_HELP_CLASS role="status">"Chưa tải được danh mục thẻ."</p>
                {on_retry_catalog.map(|retry| view! {
                    <Button variant=ButtonVariant::Text on_press=move |_| {
                        focus_query();
                        retry.run(());
                    }>"Tải lại danh mục"</Button>
                })}
            }
            .into_any(),
            CatalogFacts::Unavailable => view! {
                <Text role=TypeRole::Caption tone=TextTone::Muted>
                    "Chưa tải được danh mục dạng bài. Thẻ đã chọn vẫn được giữ."
                </Text>
            }
            .into_any(),
            CatalogFacts::Ready { forms, .. } if forms.is_empty() && compact => ().into_any(),
            CatalogFacts::Ready { forms, .. } if forms.is_empty() => view! {
                <Text role=TypeRole::Caption tone=TextTone::Muted>"Danh mục chưa có dạng bài nào."</Text>
            }
            .into_any(),
            CatalogFacts::Ready { forms, .. } if compact => {
                let options = forms
                    .into_iter()
                    .map(|tag| ChoiceOption::new(tag.id, tag.label))
                    .collect::<Vec<_>>();
                view! {
                    <Select id=format!("{id}-form-select") label="Dạng bài" placeholder="Chưa chọn"
                        variant=SelectVariant::Standard
                        options
                        value=Signal::derive(move || form.get().map(|tag| tag.id))
                        on_change=on_form />
                }
                .into_any()
            }
            CatalogFacts::Ready { forms, .. } => view! {
                <div class=TAG_CHIPS_CLASS>
                    {forms
                        .into_iter()
                        .map(|tag| {
                            let picked = tag.id.clone();
                            let current = tag.id.clone();
                            view! {
                                <FilterChip id=format!("{id}-form-{}", tag.id) label=tag.label
                                    selected=Signal::derive(move || form.with(|f| f.as_ref().is_some_and(|f| f.id == current)))
                                    on_toggle=move |on: bool| on_form.run(on.then(|| picked.clone())) />
                            }
                        })
                        .collect_view()}
                </div>
            }
            .into_any(),
        }
        }
    };
    let form_description = move || {
        form.get().and_then(|f| {
            f.description
                .map(|d| view! { <p class=TAG_HELP_CLASS>{format!("{}: {d}", f.label)}</p> })
        })
    };

    let theme_chips = {
        let id = id.clone();
        let query_id = query_id.clone();
        move || {
            let list = themes.get();
            if list.is_empty() {
                // The legend's 0/3 count already says it.
                return ().into_any();
            }
            let count = list.len();
            view! {
                <ul class=TAG_CHIPS_CLASS aria-label="Chủ đề đã chọn">
                    {list
                        .into_iter()
                        .enumerate()
                        .map(|(index, tag)| {
                            let removed = tag.clone();
                            let retired = tag.id.clone();
                            let chip = format!("{id}-theme-{index}");
                            let label = format!("Bỏ chủ đề {}", tag.label);
                            let id = id.clone();
                            let query_id = query_id.clone();
                            view! {
                                <li class="flex [min-inline-size:0] [max-inline-size:100%]">
                                    <TagChip id=chip tag remove_label=label
                                        on_remove=move |_| {
                                            on_remove_theme.run(removed.id.clone());
                                            announced.set(format!("Đã bỏ {}. {}/{THEME_LIMIT} chủ đề.", removed.label, count - 1));
                                            // The next chip takes this index; else the previous; else the field.
                                            let id = id.clone();
                                            let query_id = query_id.clone();
                                            request_animation_frame(move || {
                                                let next = format!("{id}-theme-{index}-remove");
                                                let previous = index
                                                    .checked_sub(1)
                                                    .map(|i| format!("{id}-theme-{i}-remove"));
                                                let _ = (index + 1 < count && focus_id(&next))
                                                    || previous.is_some_and(|p| focus_id(&p))
                                                    || focus_id(&query_id);
                                            });
                                        }
                                        on_replace=move |successor: String| on_replace_theme.run((retired.clone(), successor)) />
                                </li>
                            }
                        })
                        .collect_view()}
                </ul>
            }
            .into_any()
        }
    };

    let on_keydown = move |ev: leptos::ev::KeyboardEvent| {
        // 229 is a key the input method took. Its Enter only ends the composition.
        if ev.is_composing() || ev.key_code() == 229 {
            return;
        }
        match ev.key().as_str() {
            key @ ("ArrowDown" | "ArrowUp") if open.get_untracked() => {
                ev.prevent_default();
                moved.set(
                    shown.with_untracked(|s| s.step(active.get_untracked(), key == "ArrowDown")),
                );
            }
            "Enter" => {
                // Never the surrounding form: an unknown word is not a request to save.
                ev.prevent_default();
                if let Some(row) = active.get_untracked()
                    && let Some(option) = shown.with_untracked(|s| s.rows.get(row).cloned())
                {
                    add(option.tag);
                }
            }
            "Escape" if !query.with_untracked(String::is_empty) => {
                ev.prevent_default();
                ev.stop_propagation();
                ask(String::new(), false);
            }
            _ => {}
        }
    };

    #[cfg(target_arch = "wasm32")]
    {
        let options_id = options_id.clone();
        let id = id.clone();
        Effect::new(move |_| {
            let Some(input) = input.get() else { return };
            let full = full.get();
            input.set_placeholder(if full {
                "Đã đủ 3 chủ đề"
            } else {
                "Thêm chủ đề"
            });
            for (name, value) in [
                ("role", "combobox"),
                ("aria-autocomplete", "list"),
                ("aria-haspopup", "listbox"),
                ("aria-controls", options_id.as_str()),
                ("aria-expanded", if open.get() { "true" } else { "false" }),
                ("autocomplete", "off"),
                ("autocapitalize", "none"),
                ("enterkeyhint", "done"),
            ] {
                let _ = input.set_attribute(name, value);
            }
            let _ = if full {
                input.set_attribute("aria-disabled", "true")
            } else {
                input.remove_attribute("aria-disabled")
            };
            let _ = match active.get() {
                Some(row) => {
                    input.set_attribute("aria-activedescendant", &format!("{id}-option-{row}"))
                }
                None => input.remove_attribute("aria-activedescendant"),
            };
        });
    }
    // Only the arrows scroll: a list that just opened shows its first row already.
    #[cfg(target_arch = "wasm32")]
    {
        let id = id.clone();
        Effect::new(move |_| {
            if let Some(row) = moved.get()
                && let Some(option) = document().get_element_by_id(&format!("{id}-option-{row}"))
            {
                let options = leptos::web_sys::ScrollIntoViewOptions::new();
                options.set_block(leptos::web_sys::ScrollLogicalPosition::Nearest);
                option.scroll_into_view_with_scroll_into_view_options(&options);
            }
        });
    }

    let rows = {
        let id = id.clone();
        move || {
            shown
                .with(|shown| shown.rows.clone())
                .into_iter()
                .enumerate()
                .map(|(row, option)| {
                    let TagOption { tag, via_alias, spans } = option;
                    let chosen = tag.clone();
                    let label = if spans.is_empty() {
                        tag.label.clone().into_any()
                    } else {
                        spans
                            .into_iter()
                            .map(|(text, matched)| if matched {
                                view! { <b>{text}</b> }.into_any()
                            } else {
                                text.into_any()
                            })
                            .collect_view()
                            .into_any()
                    };
                    view! {
                        <li id=format!("{id}-option-{row}") class="vk-tag-option" role="option"
                            aria-selected=move || if active.get() == Some(row) { "true" } else { "false" }
                            data-tag=tag.id.clone()
                            on:click=move |_| add(chosen.clone())>
                            <span class="vk-tag-option__label">
                                <span>{label}</span>
                                {via_alias.map(|alias| view! { <small>{format!("qua tên “{alias}”")}</small> })}
                                {tag.description.map(|text| view! { <small>{text}</small> })}
                            </span>
                            <span class="vk-tag-option__key" aria-hidden="true">"Enter"</span>
                        </li>
                    }
                })
                .collect_view()
        }
    };
    let retry = move || {
        shown.with(|shown| shown.retry && !shown.stale).then(|| {
            view! {
                <Button variant=ButtonVariant::Text
                    on_press=move |_| ask(query.get_untracked(), false)>"Tìm lại"</Button>
            }
        })
    };

    view! {
        <div
            class="vk-tag-selector grid gap-vk-6 [min-inline-size:0]"
            data-compact=compact.then_some("true")
            id=id.clone()
            tabindex=compact.then_some("-1")
        >
            <fieldset class=TAG_GROUP_CLASS id=format!("{id}-form") hidden=move || !has_form()>
                <legend class=TAG_LEGEND_CLASS class:sr-only=compact>
                    "Dạng bài" {(!compact).then(|| view! { <span class="vk-tag-group__count">" · chọn 1"</span> })}
                </legend>
                {form_chip}
                {form_choices}
                {form_description}
            </fieldset>
            <fieldset class=TAG_GROUP_CLASS id=format!("{id}-themes")>
                <legend class="vk-tag-group__legend vk-tag-group__legend--count p-0">
                    <span>"Chủ đề"</span>
                    " "
                    <span class="vk-tag-group__count">{move || format!("{}/{THEME_LIMIT}", themes.with(Vec::len))}</span>
                </legend>
                <div class="vk-tag-combobox" data-open=move || open.get().then_some("true")
                    on:keydown=on_keydown
                    on:focusin=move |_| focused.set(true)
                    on:focusout=move |ev| {
                        // Tab from the field to “Tìm lại” stays inside, so the list stays too.
                        use leptos::wasm_bindgen::JsCast;
                        let within = ev
                            .related_target()
                            .and_then(|to| to.dyn_into::<leptos::web_sys::Element>().ok())
                            .is_some_and(|to| to.closest(".vk-tag-combobox").is_ok_and(|b| b.is_some()));
                        focused.set(within);
                    }>
                    <TextField id=query_id label="Thêm chủ đề" value=query input_ref=input
                        described_by=Some(limit_id.clone())
                        mode=Signal::derive(move || if full.get() { FieldMode::ReadOnly } else { FieldMode::Editable })
                        on_input=move |input: TextInput| ask(input.value, input.composing) />
                    // The list belongs to the field: a press inside it must not take the focus.
                    <div class="vk-tag-combobox__list" hidden=move || !open.get()
                        on:mousedown=|ev| ev.prevent_default()>
                        <Show when=move || shown.with(|s| s.note.is_some())>
                            <p class="vk-tag-combobox__note">{move || shown.with(|s| s.note.clone())}</p>
                        </Show>
                        <ul id=options_id role="listbox" aria-label="Gợi ý chủ đề"
                            hidden=move || shown.with(|s| s.rows.is_empty())>
                            {rows}
                        </ul>
                        {retry}
                    </div>
                    <p id=limit_id class="vk-ui-visually-hidden">
                        {move || full.get().then_some("Đã đủ 3 chủ đề. Bỏ một chủ đề để thêm chủ đề khác.")}
                    </p>
                    <p id=status_id class="vk-ui-visually-hidden" role="status" aria-atomic="true">
                        {move || if open.get() { shown.with(Shown::status) } else { announced.get() }}
                    </p>
                </div>
                {theme_chips}
            </fieldset>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(view: impl FnOnce() -> AnyView + 'static) -> String {
        Owner::new().with(|| view().to_html())
    }

    fn retired() -> TagFacts {
        TagFacts {
            retired: true,
            successor: Some(TagLink {
                id: "mua".into(),
                label: "Mùa".into(),
            }),
            ..TagFacts::active("do-thi", "Đô thị")
        }
    }

    #[test]
    fn a_chip_names_its_removal_and_writes_its_state() {
        let html = render(|| {
            view! { <TagChip id="t" tag=retired() remove_label="Bỏ chủ đề Đô thị"
            on_remove=|_| {} on_replace=|_: String| {} /> }
            .into_any()
        });
        assert!(html.contains("aria-label=\"Bỏ chủ đề Đô thị\""), "{html}");
        assert!(html.contains("Đã ngừng dùng"));
        assert!(html.contains("Thay bằng “Mùa”"));
        assert!(html.contains("aria-describedby=\"t-note\""));
        assert!(html.contains("data-status=\"retired\""));
        let active = render(|| {
            view! { <TagChip id="a" tag=TagFacts::active("ky-uc", "Ký ức") remove_label="Bỏ chủ đề Ký ức"
                on_remove=|_| {} /> }
            .into_any()
        });
        assert!(!active.contains("a-note") && !active.contains("Thay bằng"));
    }

    fn catalog(themes: &[&str], truncated: bool) -> CatalogFacts {
        CatalogFacts::Ready {
            forms: vec![
                TagFacts::active("tan-van", "Tản văn"),
                TagFacts::active("tho", "Thơ"),
            ],
            themes: themes.iter().map(|t| TagFacts::active(*t, *t)).collect(),
            truncated,
        }
    }

    fn ready(themes: &[&str]) -> TagOptions {
        TagOptions::Ready(
            themes
                .iter()
                .map(|t| TagOption::plain(TagFacts::active(*t, *t)))
                .collect(),
        )
    }

    fn labels(shown: &Shown) -> Vec<&str> {
        shown.rows.iter().map(|r| r.tag.label.as_str()).collect()
    }

    fn selector(
        compact: bool,
        themes: Vec<TagFacts>,
        catalog: CatalogFacts,
        query: &str,
        options: TagOptions,
    ) -> String {
        let query = query.to_string();
        render(move || {
            view! {
                <TagSelector id="work-tags" compact
                    form=Signal::stored(Some(TagFacts::active("tan-van", "Tản văn")))
                    themes=Signal::stored(themes) catalog=Signal::stored(catalog)
                    query=Signal::stored(query) options=Signal::stored(options)
                    on_form=|_| {} on_add_theme=|_| {} on_remove_theme=|_| {}
                    on_replace_theme=|_| {} on_query=|_| {} />
            }
            .into_any()
        })
    }

    #[test]
    fn the_first_match_is_ready_for_enter_and_the_arrows_stop_at_the_ends() {
        // #1435 AC-04, AC-05.
        let all = catalog(&["Quê hương", "Quên lãng", "Mùa"], false);
        let shown = Shown::of(
            None,
            &ready(&["Quê hương", "Quên lãng"]),
            &all,
            &[],
            " que ",
        );
        assert_eq!(labels(&shown), ["Quê hương", "Quên lãng"]);
        assert_eq!((shown.note.as_deref(), shown.active(None)), (None, Some(0)));
        assert_eq!(shown.step(Some(0), true), Some(1));
        assert_eq!(shown.step(Some(1), true), Some(1));
        assert_eq!(shown.step(Some(1), false), Some(0));
        assert_eq!(shown.step(Some(0), false), Some(0));
        assert_eq!(shown.status(), "2 gợi ý.");
        // A blank field lists nothing at all.
        assert_eq!(
            Shown::of(None, &TagOptions::Idle, &all, &[], "  "),
            Shown::default()
        );
    }

    #[test]
    fn an_unknown_topic_shows_the_catalog_and_marks_nothing_for_enter() {
        // #1435 AC-06.
        let chosen = [TagFacts::active("Mùa", "Mùa")];
        let all = catalog(&["Quê hương", "Mùa", "Biển"], false);
        let shown = Shown::of(None, &ready(&[]), &all, &chosen, "vũ trụ");
        assert_eq!(
            shown.note.as_deref(),
            Some("Không có “vũ trụ”. Các chủ đề đang có:")
        );
        assert_eq!(labels(&shown), ["Quê hương", "Biển"]);
        assert_eq!(shown.active(None), None);
        assert_eq!(shown.step(None, false), None);
        let first = shown.step(None, true);
        assert_eq!((first, shown.active(first)), (Some(0), Some(0)));
        // A partial list never claims to be the whole catalog, and a missing one lists nothing.
        let part = Shown::of(None, &ready(&[]), &catalog(&["Biển"], true), &[], "x");
        assert!(part.note.unwrap().contains("Một số chủ đề đang có"));
        let none = Shown::of(None, &ready(&[]), &CatalogFacts::Unavailable, &[], "x");
        assert_eq!(
            (none.note.as_deref(), none.rows.len()),
            (Some("Không có “x”."), 0)
        );
    }

    #[test]
    fn rows_of_older_words_stay_in_place_but_no_key_chooses_them() {
        let all = catalog(&["Mưa", "Mùa"], false);
        let first = Shown::of(None, &ready(&["Mưa", "Mùa"]), &all, &[], "m");
        let waiting = Shown::of(Some(&first), &TagOptions::Loading, &all, &[], "mùa");
        assert_eq!(labels(&waiting), ["Mưa", "Mùa"]);
        assert_eq!(
            (waiting.active(None), waiting.active(Some(1))),
            (None, None)
        );
        assert_eq!(waiting.step(None, true), None);
        assert_eq!(
            waiting.status(),
            "",
            "nothing is announced for a list that is about to change"
        );
        let answered = Shown::of(Some(&waiting), &ready(&["Mùa"]), &all, &[], "mùa");
        assert_eq!(
            (labels(&answered), answered.active(None)),
            (vec!["Mùa"], Some(0))
        );
        // With nothing to keep, the wait is said.
        let blank = Shown::of(None, &TagOptions::Loading, &all, &[], "m");
        assert_eq!(blank.note.as_deref(), Some("Đang tìm chủ đề…"));
    }

    #[test]
    fn chosen_topics_are_not_offered_and_a_failed_search_offers_another_try() {
        let chosen = [TagFacts::active("Mùa", "Mùa")];
        let all = catalog(&["Mùa", "Biển"], false);
        let shown = Shown::of(None, &ready(&["Mùa"]), &all, &chosen, "mua");
        assert_eq!(shown.note.as_deref(), Some("Đã chọn chủ đề khớp “mua”."));
        assert_eq!((shown.rows.len(), shown.active(None)), (0, None));
        let failed = Shown::of(None, &TagOptions::Unavailable, &all, &chosen, "b");
        assert!(failed.retry && failed.note.as_deref().unwrap().starts_with("Chưa tìm được"));
        assert_eq!((labels(&failed), failed.active(None)), (vec!["Biển"], None));
        let invalid = Shown::of(None, &TagOptions::Invalid, &all, &[], "!!");
        assert!(!invalid.retry && invalid.rows.is_empty());
    }

    #[test]
    fn one_field_lists_nothing_until_it_is_used() {
        for compact in [true, false] {
            let html = selector(
                compact,
                vec![TagFacts::active("ky-uc", "Ký ức"), retired()],
                catalog(&["Ký ức", "Mùa"], false),
                "",
                TagOptions::Idle,
            );
            for needle in [
                "2/3",
                "Thêm chủ đề",
                "id=\"work-tags-query\"",
                "Bỏ chủ đề Ký ức",
                "Bỏ chủ đề Đô thị",
                "role=\"status\"",
            ] {
                assert!(html.contains(needle), "missing {needle}: {html}");
            }
            for gone in [
                "popover",
                "Chọn chủ đề",
                "Xem các chủ đề có sẵn",
                "role=\"option\"",
            ] {
                assert!(!html.contains(gone), "unexpected {gone}: {html}");
            }
        }
    }

    #[test]
    fn a_match_is_marked_inside_its_label_and_names_the_alias_that_found_it() {
        let html = selector(
            true,
            Vec::new(),
            catalog(&["Ký ức"], false),
            "que",
            TagOptions::Ready(vec![TagOption {
                tag: TagFacts::active("que-huong", "Quê hương"),
                via_alias: Some("Quê nhà".into()),
                spans: vec![("Quê".into(), true), (" hương".into(), false)],
            }]),
        );
        assert!(html.contains("<b>Quê</b>"), "{html}");
        assert!(html.contains("qua tên “Quê nhà”"), "{html}");
        assert!(html.contains("role=\"listbox\""), "{html}");
    }

    #[test]
    fn three_topics_lock_the_field_and_say_how_to_free_it() {
        let three = ["a", "b", "c"].map(|t| TagFacts::active(t, t)).to_vec();
        let html = selector(true, three, catalog(&["d"], false), "", TagOptions::Idle);
        assert!(html.contains("3/3") && html.contains("readonly"), "{html}");
        assert!(
            html.contains("Đã đủ 3 chủ đề. Bỏ một chủ đề để thêm chủ đề khác."),
            "{html}"
        );
        assert!(
            html.contains("aria-describedby=\"work-tags-limit\""),
            "{html}"
        );
    }

    #[test]
    fn the_form_is_a_select_in_the_editor_and_chips_elsewhere() {
        let compact = selector(
            true,
            Vec::new(),
            catalog(&["Ký ức"], false),
            "",
            TagOptions::Idle,
        );
        assert!(
            compact.contains("<select id=\"work-tags-form-select\"")
                && compact.contains("<option value=\"\">Chưa chọn</option>"),
            "{compact}"
        );
        let chips = selector(
            false,
            Vec::new(),
            catalog(&["Ký ức"], false),
            "",
            TagOptions::Idle,
        );
        assert!(
            chips.contains("aria-pressed=\"true\"") && !chips.contains("<select"),
            "{chips}"
        );
        // A catalog without forms still keeps the topic field.
        let bare = selector(
            true,
            Vec::new(),
            CatalogFacts::Ready {
                forms: Vec::new(),
                themes: vec![TagFacts::active("ky-uc", "Ký ức")],
                truncated: false,
            },
            "",
            TagOptions::Idle,
        );
        assert!(
            bare.contains("0/3") && bare.contains("work-tags-query"),
            "{bare}"
        );
        assert!(!bare.contains("work-tags-form-select"), "{bare}");
        assert!(!bare.contains("Danh mục chưa có dạng bài nào."), "{bare}");
    }
}
