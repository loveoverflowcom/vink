//! Inputs and choices. Values are controlled by the caller and passed back raw: no trimming,
//! normalisation or parsing, so an empty string and "0" survive. Labels are real `<label>`s or
//! legends (never only a placeholder); help and error text are linked by `aria-describedby`.
//! Validation and saving belong to the caller.

use leptos::prelude::*;

use crate::action::{IconButton, Link, LinkVariant};
use crate::icons::IconName;
use crate::media::{Icon, IconSize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FieldMode {
    #[default]
    Editable,
    /// Focusable, selectable and copyable; not editable.
    ReadOnly,
    /// Not focusable; the value is shown but not submitted by a native form.
    Disabled,
}

/// Short-field presentation; every variant keeps one stable native input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FieldVariant {
    #[default]
    ExternalLabel,
    FloatingTonal,
    /// Filled Auth field for the page and Reader dialog surfaces.
    AuthTonal,
    /// Transparent background with a bottom underline indicator and persistent top label.
    Underline,
}

/// `Underline` renders an inline search input with a transparent background and bottom indicator.
/// A search that carries its own submit in one tonal surface is [`SearchBar`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SearchVariant {
    #[default]
    Field,
    Underline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TextKind {
    #[default]
    Text,
    Email,
    Url,
    Tel,
    Search,
    Password,
}

impl TextKind {
    const fn value(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Email => "email",
            Self::Url => "url",
            Self::Tel => "tel",
            Self::Search => "search",
            Self::Password => "password",
        }
    }
}

/// One edit as typed. `composing` is true while an IME composition is open; a final event with
/// `composing: false` follows `compositionend`. Validate or save only non-composing values.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct TextInput {
    pub value: String,
    pub composing: bool,
}

/// A selectable option for RadioGroup and Select.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ChoiceOption {
    pub value: String,
    pub label: String,
    pub disabled: bool,
    pub icon: Option<IconName>,
    /// One sentence on what the option means. Only [`RadioVariant::Tiles`] shows it.
    pub detail: Option<String>,
}

impl ChoiceOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
            disabled: false,
            icon: None,
            detail: None,
        }
    }

    /// Decorative icon for a renderer that presents the option's value visually.
    pub fn with_icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// What the option means, read after its name.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }
}

/// A blank message does not describe the field.
fn present(error: Option<String>) -> Option<String> {
    error.filter(|e| !e.trim().is_empty())
}

/// `{id}-help {id}-error`, only for the messages that exist.
fn described_by(id: &str, help: bool, error: bool) -> Option<String> {
    let ids: Vec<String> = [(help, "help"), (error, "error")]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, part)| format!("{id}-{part}"))
        .collect();
    (!ids.is_empty()).then(|| ids.join(" "))
}

/// How a required field says so beside its label; `aria-required` follows from it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Required {
    #[default]
    No,
    /// “(bắt buộc)” in words.
    Words,
    /// A decorative asterisk; assistive technology reads `aria-required`.
    Symbol,
}

impl Required {
    const fn new(required: bool, symbol: bool) -> Self {
        match (required, symbol) {
            (false, _) => Self::No,
            (true, false) => Self::Words,
            (true, true) => Self::Symbol,
        }
    }

    fn mark(self) -> AnyView {
        match self {
            Self::Symbol => {
                view! { <span class="vk-ui-field__required" aria-hidden="true">" *"</span> }
                    .into_any()
            }
            _ => required_mark(self == Self::Words).into_any(),
        }
    }
}

fn required_mark(required: bool) -> impl IntoView {
    required.then(|| view! { <span class="vk-ui-field__required">" (bắt buộc)"</span> })
}

fn messages(
    id: String,
    help: Signal<Option<String>>,
    error: Signal<Option<String>>,
) -> impl IntoView {
    let help_id = format!("{id}-help");
    let error_id = format!("{id}-error");
    view! {
        {move || help.get().map(|help| view! { <p class="vk-ui-field__help" id=help_id.clone()>{help}</p> })}
        {move || present(error.get()).map(|error| view! {
            <p class="vk-ui-field__error" id=error_id.clone()>
                <Icon name=IconName::Error size=IconSize::Small />
                <span>{error}</span>
            </p>
        })}
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextControl {
    Field {
        kind: TextKind,
        native_required: bool,
        inputmode: Option<&'static str>,
    },
    Area {
        rows: u16,
        grow: bool,
        unbounded: bool,
    },
    Search,
    Otp,
}

struct TextProps {
    id: String,
    value: Signal<String>,
    on_input: Callback<TextInput>,
    on_submit: Option<Callback<String>>,
    mode: Signal<FieldMode>,
    invalid: Signal<bool>,
    required: bool,
    described: Signal<Option<String>>,
    placeholder: Option<String>,
    autocomplete: Option<String>,
    autocapitalize: Option<&'static str>,
    autocorrect: Option<&'static str>,
    spellcheck: Option<&'static str>,
    name: Option<String>,
    max_length: Option<u32>,
    revealed: Signal<bool>,
    area_ref: Option<NodeRef<leptos::html::Textarea>>,
    composing: StoredValue<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputSignal<'a> {
    Input {
        is_composing: bool,
        input_type: &'a str,
        trusted: bool,
    },
    Plain {
        trusted: bool,
        autofilled: bool,
    },
}

fn composing_after_input_signal(active: bool, signal: InputSignal<'_>) -> bool {
    match signal {
        InputSignal::Input {
            is_composing: true, ..
        } => true,
        InputSignal::Input {
            input_type: "insertCompositionText" | "deleteCompositionText",
            ..
        } => active,
        InputSignal::Input { trusted: true, .. } => false,
        InputSignal::Plain {
            trusted: true,
            autofilled: true,
        } => false,
        _ => active,
    }
}

// A committed edit can supersede a composition whose end event was lost.
// Chromium sends a plain Event for native autofill. Blur or a script-generated
// input alone cannot establish that the IME has finished.
fn composing_after_input(event: &leptos::ev::Event, active: bool) -> bool {
    use leptos::{wasm_bindgen::JsCast, web_sys::InputEvent};

    let trusted = event.is_trusted();
    if let Some(input) = event.dyn_ref::<InputEvent>() {
        let input_type = input.input_type();
        composing_after_input_signal(
            active,
            InputSignal::Input {
                is_composing: input.is_composing(),
                input_type: &input_type,
                trusted,
            },
        )
    } else {
        let autofilled = active
            && trusted
            && event
                .target()
                .and_then(|t| t.dyn_into::<leptos::web_sys::Element>().ok())
                .is_some_and(|el| {
                    el.matches(":autofill").unwrap_or(false)
                        || el.matches(":-webkit-autofill").unwrap_or(false)
                });
        composing_after_input_signal(
            active,
            InputSignal::Plain {
                trusted,
                autofilled,
            },
        )
    }
}

/// The native text control. The DOM value is written only when the caller's value changes (a
/// same-value write is a no-op in browsers), so caret, selection and composition are kept.
fn text_control(control: TextControl, p: TextProps, node: NodeRef<leptos::html::Input>) -> AnyView {
    let composing = p.composing;
    let on_input = p.on_input;
    let emit = move |ev: &leptos::ev::Event, composing: bool| {
        on_input.run(TextInput {
            value: event_target_value(ev),
            composing,
        });
    };
    // Even if a host sets a value, do not render it as a password attribute in HTML.
    let is_password = matches!(
        control,
        TextControl::Field {
            kind: TextKind::Password,
            ..
        }
    );
    let initial = (!is_password).then(|| p.value.get_untracked());
    let value = p.value;
    let revealed = p.revealed;
    let invalid = move || p.invalid.get().then_some("true");
    let described = p.described;
    let required = p.required.then_some("true");
    let mode = p.mode;
    let readonly = move || mode.get() == FieldMode::ReadOnly;
    let disabled = move || mode.get() == FieldMode::Disabled;
    let on_submit = p.on_submit;
    let area_ref = p.area_ref.unwrap_or_default();
    match control {
        TextControl::Area {
            rows,
            grow,
            unbounded,
        } => view! {
            <textarea
                node_ref=area_ref
                id=p.id
                class="vk-ui-input vk-ui-input--area"
                class=("vk-ui-input--grow", grow)
                class=("[field-sizing:content]", grow)
                class=("min-h-[3lh]", grow && rows > 1)
                class=("min-h-[1lh]", grow && rows == 1)
                class=("max-h-[8lh]", grow && !unbounded)
                rows=rows
                prop:value=move || value.get()
                readonly=readonly
                disabled=disabled
                aria-invalid=invalid
                aria-required=required
                aria-describedby=move || described.get()
                placeholder=p.placeholder
                autocomplete=p.autocomplete
                name=p.name
                maxlength=p.max_length
                on:compositionstart=move |ev| { composing.set_value(true); emit(&ev, true); }
                on:compositionend=move |ev| {
                    composing.set_value(false);
                    emit(&ev, false);
                }
                on:input=move |ev: leptos::ev::Event| {
                    let active = composing_after_input(&ev, composing.get_value());
                    composing.set_value(active);
                    emit(&ev, active);
                }
            >
                {initial}
            </textarea>
        }
        .into_any(),
        TextControl::Field { .. } | TextControl::Search | TextControl::Otp => {
            let (kind, native_required) = match control {
                TextControl::Field {
                    kind,
                    native_required,
                    ..
                } => (kind.value(), p.required && native_required),
                TextControl::Otp => ("text", false),
                _ => ("search", false),
            };
            view! {
                <input
                    node_ref=node
                    id=p.id
                    class="vk-ui-input"
                    type=move || {
                        if is_password && revealed.get() { "text" } else { kind }
                    }
                    name=p.name
                    inputmode=match control {
                        TextControl::Otp => Some("numeric"),
                        TextControl::Field { inputmode, .. } => inputmode,
                        _ => None,
                    }
                    enterkeyhint=(control == TextControl::Search).then_some("search")
                    autocapitalize=p.autocapitalize
                    spellcheck=p.spellcheck.or_else(|| (control == TextControl::Search).then_some("false"))
                    maxlength=p.max_length
                    value=initial
                    prop:value=move || value.get()
                    readonly=readonly
                    disabled=disabled
                    required=native_required
                    aria-invalid=invalid
                    aria-required=required
                    aria-describedby=move || described.get()
                    placeholder=p.placeholder
                    autocomplete=p.autocomplete
                    on:compositionstart=move |ev| {
                        composing.set_value(true);
                        emit(&ev, true);
                    }
                    on:compositionend=move |ev| {
                        composing.set_value(false);
                        emit(&ev, false);
                    }
                    on:input=move |ev: leptos::ev::Event| {
                        let active = composing_after_input(&ev, composing.get_value());
                        composing.set_value(active);
                        emit(&ev, active);
                    }
                    on:keydown:capture=move |ev| {
                        use leptos::wasm_bindgen::JsCast;
                        // Chromium autofill can emit a plain Event named "keydown".
                        // Do not pass it to IME, dialog or shell keyboard shortcuts.
                        if !ev.is_instance_of::<leptos::ev::KeyboardEvent>() {
                            ev.stop_propagation();
                            return;
                        }
                        // 229: Safari's keydown for the key that ends a composition.
                        let ime = composing.get_value() || ev.is_composing() || ev.key_code() == 229;
                        if ev.key() == "Enter" && ime {
                            ev.prevent_default();
                        }
                        if let (Some(submit), false, "Enter") = (on_submit, ime, ev.key().as_str()) {
                            ev.prevent_default();
                            submit.run(event_target_value(&ev));
                        }
                    }
                />
            }
            .attr("autocorrect", p.autocorrect)
            .into_any()
        }
    }
}

#[derive(Default)]
struct SearchClear {
    available: Signal<bool>,
    id: Option<String>,
    on_clear: Option<Callback<()>>,
}

/// One text control and everything around it, by name. [`TextParts::new`] takes what every field
/// needs; a component then names only the parts it offers.
struct TextParts {
    control: TextControl,
    id: String,
    label: String,
    value: Signal<String>,
    on_input: Callback<TextInput>,
    on_submit: Option<Callback<String>>,
    help: Option<String>,
    error: Signal<Option<String>>,
    required: Required,
    mode: Signal<FieldMode>,
    placeholder: Option<String>,
    autocomplete: Option<String>,
    autocapitalize: Option<&'static str>,
    autocorrect: Option<&'static str>,
    spellcheck: Option<&'static str>,
    name: Option<String>,
    max_length: Option<u32>,
    input_ref: Option<NodeRef<leptos::html::Input>>,
    area_ref: Option<NodeRef<leptos::html::Textarea>>,
    variant: FieldVariant,
    reveal_password: bool,
    leading: Option<IconName>,
    /// An existing element read before inline help and errors.
    description_id: Option<String>,
    actions: Option<ViewFn>,
    search_clear: SearchClear,
}

impl TextParts {
    fn new(
        control: TextControl,
        id: String,
        label: String,
        value: Signal<String>,
        on_input: Callback<TextInput>,
    ) -> Self {
        Self {
            control,
            id,
            label,
            value,
            on_input,
            on_submit: None,
            help: None,
            error: Signal::default(),
            required: Required::No,
            mode: Signal::default(),
            placeholder: None,
            autocomplete: None,
            autocapitalize: None,
            autocorrect: None,
            spellcheck: None,
            name: None,
            max_length: None,
            input_ref: None,
            area_ref: None,
            variant: FieldVariant::default(),
            reveal_password: false,
            leading: None,
            description_id: None,
            actions: None,
            search_clear: SearchClear::default(),
        }
    }
}

fn text_field(parts: TextParts) -> impl IntoView {
    let TextParts {
        control,
        id,
        label,
        value,
        on_input,
        on_submit,
        help,
        error,
        required,
        mode,
        placeholder,
        autocomplete,
        autocapitalize,
        autocorrect,
        spellcheck,
        name,
        max_length,
        input_ref,
        area_ref,
        variant,
        reveal_password,
        leading,
        description_id,
        actions,
        search_clear,
    } = parts;
    let invalid = Signal::derive(move || present(error.get()).is_some());
    let help = Signal::derive(move || {
        present(help.clone()).or_else(|| {
            (mode.get() == FieldMode::Disabled).then(|| "Tính năng chưa khả dụng.".into())
        })
    });
    let described = {
        let id = id.clone();
        Signal::derive(move || {
            let messages = described_by(&id, help.with(Option::is_some), invalid.get());
            match (&description_id, messages) {
                (Some(context), Some(messages)) => Some(format!("{context} {messages}")),
                (Some(context), None) => Some(context.clone()),
                (None, messages) => messages,
            }
        })
    };
    let floating = matches!(
        variant,
        FieldVariant::FloatingTonal | FieldVariant::AuthTonal
    );
    let node = input_ref.unwrap_or_default();
    let password_toggle = reveal_password
        && matches!(
            control,
            TextControl::Field {
                kind: TextKind::Password,
                ..
            }
        );
    let reveal = move || password_toggle && mode.get() != FieldMode::Disabled;
    let revealed = RwSignal::new(false);
    if password_toggle {
        Effect::new(move |_| {
            if mode.get() == FieldMode::Disabled {
                revealed.set(false);
            }
        });
    }
    let reveal_id = format!("{id}-reveal");
    let composing = StoredValue::new(false);
    let props = TextProps {
        id: id.clone(),
        value,
        on_input,
        on_submit,
        mode,
        invalid,
        required: required != Required::No,
        described,
        placeholder: if floating {
            Some(placeholder.unwrap_or_else(|| " ".into()))
        } else {
            placeholder
        },
        autocomplete,
        autocapitalize,
        autocorrect,
        spellcheck,
        name,
        max_length,
        revealed: Signal::derive(move || reveal() && revealed.get()),
        area_ref,
        composing,
    };
    let search = control == TextControl::Search;
    let otp = control == TextControl::Otp;
    let clear_id = search_clear.id.unwrap_or_else(|| format!("{id}-clear"));
    let clear_available = search_clear.available;
    let on_clear = search_clear.on_clear;
    let has_actions = actions.is_some().then_some("true");
    let clear = move || {
        (search
            && (clear_available.get() || !value.get().is_empty())
            && mode.get() == FieldMode::Editable)
            .then(|| {
                view! {
                    <IconButton
                        id=clear_id.clone()
                        icon=IconName::Close
                        label="Xóa chữ tìm"
                        on_press=move |_| {
                            composing.set_value(false);
                            on_input.run(TextInput { value: String::new(), composing: false });
                            if let Some(on_clear) = on_clear {
                                on_clear.run(());
                            }
                            if let Some(input) = node.get_untracked() {
                                let _ = input.focus();
                            }
                        }
                    />
                }
            })
    };
    view! {
        <div
            class=match variant {
                FieldVariant::ExternalLabel => "vk-ui-field",
                FieldVariant::FloatingTonal => "vk-ui-field vk-ui-field--floating",
                FieldVariant::AuthTonal => "vk-ui-field vk-ui-field--floating vk-ui-field--auth",
                FieldVariant::Underline => "vk-ui-field vk-ui-field--underline",
            }
            data-mode=move || match mode.get() {
                FieldMode::Editable => "editable",
                FieldMode::ReadOnly => "read-only",
                FieldMode::Disabled => "disabled",
            }
            data-invalid=move || invalid.get().then_some("true")
            data-otp=otp.then_some("true")
        >
            {(!floating).then(|| view! {
                <label class="vk-ui-field__label" for=id.clone() id=format!("{id}-label")>
                    {label.clone()}
                    {required.mark()}
                </label>
            })}
            <div class="vk-ui-field__control" data-search=search.then_some("true")
                data-reveal=move || reveal().then_some("true") data-leading=leading.map(|_| "true")
                data-actions=has_actions>
                {if search { Some(IconName::Search) } else { leading }.map(|name| view! { <Icon name /> })}
                {text_control(control, props, node)}
                {otp.then(|| view! {
                    <div class="vk-ui-otp__indicators" aria-hidden="true">
                        {(0..6).map(|_| view! { <span></span> }).collect_view()}
                    </div>
                })}
                {floating.then(|| view! {
                    <label class="vk-ui-field__label" for=id.clone() id=format!("{id}-label")>
                        {label}
                        {required.mark()}
                    </label>
                })}
                {clear}
                {actions.map(|actions| view! {
                    // A pointer press leaves focus and caret in the text. An open composition
                    // still ends by blur, so the host acts on the finished word.
                    <span class="vk-ui-field__actions" on:mousedown=move |ev| {
                        if !composing.get_value() {
                            ev.prevent_default();
                        }
                    }>{actions.run()}</span>
                })}
                <Show when=reveal>
                    // Toggling a native type keeps the same node. Keep the caret even on a
                    // browser that resets selection when changing the input's type.
                    <span class="vk-ui-field__reveal" on:mousedown=move |ev| {
                        if node.get_untracked().is_some_and(|input| {
                            input.matches(":focus").unwrap_or(false)
                        }) {
                            ev.prevent_default();
                        }
                    }>
                        <IconButton id=reveal_id.clone() icon=IconName::Visibility
                            pressed_icon=IconName::VisibilityOff label="Hiển thị mật khẩu"
                            pressed=Signal::derive(move || revealed.get())
                            on_press=move |_| {
                                let next = !revealed.get_untracked();
                                if let Some(input) = node.get_untracked() {
                                    let start = input.selection_start().ok().flatten();
                                    let end = input.selection_end().ok().flatten();
                                    let direction = input.selection_direction().ok().flatten();
                                    input.set_type(if next { "text" } else { "password" });
                                    if let (Some(start), Some(end)) = (start, end) {
                                        let _ = input.set_selection_range_with_direction(
                                            start, end, direction.as_deref().unwrap_or("none"),
                                        );
                                    }
                                }
                                revealed.set(next);
                            } />
                    </span>
                </Show>
            </div>
            {messages(id, help, error)}
        </div>
    }
}

#[component]
pub fn TextField(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional)] required: bool,
    /// Display a decorative asterisk while retaining aria-required.
    #[prop(optional)]
    required_symbol: bool,
    /// Also set the input's HTML required attribute. Hosts with an inline commit can opt in
    /// without letting browser validation intercept a host form's submit.
    #[prop(optional)]
    native_required: bool,
    #[prop(optional, into)] mode: Signal<FieldMode>,
    #[prop(optional)] kind: TextKind,
    /// Virtual keyboard hint independent of HTML type and its validation.
    #[prop(optional)]
    inputmode: Option<&'static str>,
    #[prop(optional)] variant: FieldVariant,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional, into)] autocomplete: Option<String>,
    #[prop(optional)] autocapitalize: Option<&'static str>,
    #[prop(optional)] autocorrect: Option<&'static str>,
    #[prop(optional)] spellcheck: Option<&'static str>,
    #[prop(optional, into)] name: Option<String>,
    #[prop(optional)] max_length: Option<u32>,
    #[prop(optional)] input_ref: Option<NodeRef<leptos::html::Input>>,
    /// Web password field only. Each mounted field starts hidden.
    #[prop(optional)]
    reveal_password: bool,
    /// Decorative icon inside the control. The native label still names the field.
    #[prop(optional)]
    leading: Option<IconName>,
    /// An existing context element, read before inline help and errors.
    #[prop(optional_no_strip)]
    described_by: Option<String>,
    /// Up to two icon actions inside an `Underline` control, after the input in tab order. Their
    /// space stays reserved while the slot renders nothing.
    #[prop(optional, into)]
    actions: Option<ViewFn>,
) -> impl IntoView {
    let control = TextControl::Field {
        kind,
        inputmode,
        native_required,
    };
    text_field(TextParts {
        help,
        error,
        required: Required::new(required, required_symbol),
        mode,
        placeholder,
        autocomplete,
        autocapitalize,
        autocorrect,
        spellcheck,
        name,
        max_length,
        input_ref,
        variant,
        reveal_password,
        leading,
        description_id: described_by,
        actions,
        ..TextParts::new(control, id, label, value, on_input)
    })
}

/// A six-position code with one native selection, keyboard target and autofill value.
/// The host owns validation, submission and secret lifetime.
#[component]
pub fn OtpField(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    input_ref: NodeRef<leptos::html::Input>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional, into)] mode: Signal<FieldMode>,
    #[prop(optional_no_strip)] described_by: Option<String>,
) -> impl IntoView {
    let value = Signal::stored(String::new());
    text_field(TextParts {
        error,
        required: Required::Words,
        mode,
        autocomplete: Some("one-time-code".into()),
        name: Some("code".into()),
        max_length: Some(12),
        input_ref: Some(input_ref),
        variant: FieldVariant::Underline,
        description_id: described_by,
        ..TextParts::new(TextControl::Otp, id, label, value, on_input)
    })
}

/// Multi-line text. Newlines, blank lines (stanza gaps) and leading spaces are kept verbatim.
#[component]
pub fn TextArea(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] mode: Signal<FieldMode>,
    #[prop(optional)] variant: FieldVariant,
    #[prop(default = 4)] rows: u16,
    /// Fit content up to eight line heights; a one-row field starts at one line, otherwise three.
    #[prop(optional)]
    grow: bool,
    /// Allow a growing field to show all lines instead of its usual eight-line cap.
    #[prop(optional)]
    grow_unbounded: bool,
    #[prop(optional, into)] placeholder: Option<String>,
    /// An existing context element, read before inline help and errors.
    #[prop(optional_no_strip)]
    described_by: Option<String>,
    /// Optional native-node reference for owners that restore focus or selection.
    #[prop(optional)]
    textarea_ref: Option<NodeRef<leptos::html::Textarea>>,
    /// Up to two icon actions inside an `Underline` control, after the input in tab order. Their
    /// space stays reserved while the slot renders nothing.
    #[prop(optional, into)]
    actions: Option<ViewFn>,
) -> impl IntoView {
    let control = TextControl::Area {
        rows,
        grow,
        unbounded: grow_unbounded,
    };
    text_field(TextParts {
        help,
        error,
        required: Required::new(required, false),
        mode,
        placeholder,
        area_ref: textarea_ref,
        variant,
        description_id: described_by,
        actions,
        ..TextParts::new(control, id, label, value, on_input)
    })
}

/// A search input with a clear button while it has text. Enter calls `on_submit` unless an IME
/// composition is open. Searching and debouncing are the caller's.
#[component]
pub fn SearchField(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(optional, into)] on_submit: Option<Callback<String>>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional)] mode: FieldMode,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional)] variant: SearchVariant,
    #[prop(optional, into)] name: Option<String>,
    /// Keep clear available while a host query is still applied, even if the local buffer is blank.
    #[prop(optional, into)]
    clear_available: Signal<bool>,
    #[prop(optional, into)] clear_id: Option<String>,
    #[prop(optional, into)] on_clear: Option<Callback<()>>,
    #[prop(optional)] input_ref: Option<NodeRef<leptos::html::Input>>,
) -> impl IntoView {
    text_field(TextParts {
        on_submit,
        help,
        mode: mode.into(),
        placeholder,
        name,
        input_ref,
        variant: match variant {
            SearchVariant::Field => FieldVariant::ExternalLabel,
            SearchVariant::Underline => FieldVariant::Underline,
        },
        search_clear: SearchClear {
            available: clear_available,
            id: clear_id,
            on_clear,
        },
        ..TextParts::new(TextControl::Search, id, label, value, on_input)
    })
}

/// Enter in the field also clicks the form's submit button: that click has no pointer behind it
/// and focus is still in the field.
fn submitted_by_enter(event: &leptos::ev::MouseEvent, field: NodeRef<leptos::html::Input>) -> bool {
    event.detail() == 0
        && field
            .get_untracked()
            .is_some_and(|input| input.matches(":focus").unwrap_or(false))
}

/// A search with its own native submit and clear in one tonal surface. The label stays the
/// accessible name and is the placeholder unless the caller gives a shorter one. The host owns its
/// form, query and navigation.
#[component]
pub fn SearchBar(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] value: Signal<String>,
    #[prop(into)] on_input: Callback<TextInput>,
    #[prop(optional, into)] on_submit: Option<Callback<String>>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional)] mode: FieldMode,
    #[prop(optional, into)] placeholder: Option<String>,
    /// Short visible placeholder for a narrow bar.
    #[prop(optional, into)]
    compact_placeholder: Option<String>,
    #[prop(optional, into)] name: Option<String>,
    /// Native fallback of clear. The host callback handles unmodified hydrated activation.
    #[prop(optional, into)]
    clear_href: Option<Signal<String>>,
    /// Keep clear available while a host query is still applied, even if the local buffer is blank.
    #[prop(optional, into)]
    clear_available: Signal<bool>,
    #[prop(optional, into)] clear_id: Option<String>,
    #[prop(optional, into)] on_clear: Option<Callback<()>>,
    /// Slot before the submit button or the query, e.g. a way back out of a search dock.
    #[prop(optional, into)]
    leading: Option<ViewFn>,
    /// Put the submit button after clear, at the end of the bar. While the field is blank it
    /// keeps its place, and pressing it only returns focus to the field.
    #[prop(optional)]
    submit_at_end: bool,
) -> impl IntoView {
    let node = NodeRef::<leptos::html::Input>::new();
    let clear_id = clear_id.unwrap_or_else(|| format!("{id}-clear"));
    let help =
        help.or_else(|| (mode == FieldMode::Disabled).then(|| "Tính năng chưa khả dụng.".into()));
    let described = described_by(&id, help.is_some(), false);
    let composing = StoredValue::new(false);
    let props = TextProps {
        id: id.clone(),
        value,
        on_input,
        on_submit,
        mode: mode.into(),
        invalid: Signal::default(),
        required: false,
        described: Signal::stored(described),
        placeholder: placeholder.or_else(|| Some(label.clone())),
        autocomplete: None,
        autocapitalize: None,
        autocorrect: None,
        spellcheck: None,
        name,
        max_length: None,
        revealed: Signal::default(),
        area_ref: None,
        composing,
    };
    let clear = Callback::new(move |()| {
        composing.set_value(false);
        on_input.run(TextInput {
            value: String::new(),
            composing: false,
        });
        if let Some(clear) = on_clear {
            clear.run(());
        }
        if let Some(input) = node.get_untracked() {
            let _ = input.focus();
        }
    });
    let submit_button = move || {
        view! {
            <button type="submit" class="vk-ui-icon-button" aria-label="Tìm kiếm"
                disabled=move || mode != FieldMode::Editable
                on:click=move |event| {
                    if submit_at_end {
                        let input = node.get_untracked();
                        // A press can leave a word composing in the field; leaving it commits it.
                        // Enter never gets here then: the field keeps it for the input method.
                        if composing.get_value() && let Some(input) = &input {
                            let _ = input.blur();
                        }
                        if value.with_untracked(|text| text.trim().is_empty())
                            && !submitted_by_enter(&event, node)
                        {
                            event.prevent_default();
                            if let Some(input) = &input {
                                let _ = input.focus();
                            }
                            return;
                        }
                    }
                    if let Some(submit) = on_submit {
                        event.prevent_default();
                        submit.run(value.get_untracked());
                    }
                }>
                <Icon name=IconName::Search />
            </button>
        }
    };
    view! {
        <div class="vk-ui-field vk-ui-search">
            <div class="vk-ui-search__shell">
                {leading.map(|slot| slot.run())}
                {(!submit_at_end).then(submit_button)}
                <div class="vk-ui-search__query">
                    {text_control(TextControl::Search, props, node)}
                    <label class="vk-ui-visually-hidden" for=id.clone() id=format!("{id}-label")>{label}</label>
                    {compact_placeholder.map(|text| view! {
                        <span class="vk-ui-search__compact-placeholder" aria-hidden="true">{text}</span>
                    })}
                </div>
                {move || (mode == FieldMode::Editable && (clear_available.get() || !value.get().is_empty())).then(|| {
                    if let Some(href) = clear_href {
                        view! {
                            <Link href=href variant=LinkVariant::Standalone
                                attr:class="vk-ui-search__clear" attr:id=clear_id.clone() attr:aria-label="Xóa tìm kiếm"
                                on:click=move |event: leptos::ev::MouseEvent| {
                                    if on_clear.is_some() && event.button() == 0 && !event.meta_key() && !event.ctrl_key() && !event.shift_key() && !event.alt_key() {
                                        event.prevent_default();
                                        clear.run(());
                                    }
                                }><Icon name=IconName::Close /></Link>
                        }.into_any()
                    } else {
                        view! { <IconButton icon=IconName::Close label="Xóa chữ tìm" id=clear_id.clone() on_press=clear /> }.into_any()
                    }
                })}
                {submit_at_end.then(submit_button)}
            </div>
            {messages(id, Signal::stored(help), Signal::default())}
        </div>
    }
}

/// After a change, put the DOM back to the caller's value: a caller that rejects the change
/// keeps the control truthful. A same-value write is a no-op.
fn resync_checked(ev: &leptos::ev::Event, checked: bool) {
    use leptos::wasm_bindgen::JsCast;
    if let Some(input) = ev
        .target()
        .and_then(|t| t.dyn_into::<leptos::web_sys::HtmlInputElement>().ok())
    {
        input.set_checked(checked);
    }
}

/// A caller that keeps its value after a radio change also gets that radio checked again: the
/// browser has already unchecked it when the picked radio became checked.
fn recheck_radio(id: &str) {
    use leptos::wasm_bindgen::JsCast;
    if let Some(input) = document()
        .get_element_by_id(id)
        .and_then(|el| el.dyn_into::<leptos::web_sys::HtmlInputElement>().ok())
    {
        input.set_checked(true);
    }
}

const CHOICE_TARGET_CLASS: &str =
    "vk-ui-choice__target items-center [inline-size:fit-content] [max-inline-size:100%]";
const CHOICE_INPUT_CLASS: &str =
    "vk-ui-choice__input flex-none m-0 accent-vk-primary [cursor:inherit]";
const CHOICE_LABEL_CLASS: &str = "vk-ui-choice__label wrap-anywhere";
const SEGMENT_TARGET_CLASS: &str = "vk-ui-choice__target vk-ui-segmented__target";
const TILE_TARGET_CLASS: &str = "vk-ui-choice__target vk-ui-tile";
const TILE_INPUT_CLASS: &str = "vk-ui-choice__input vk-ui-tile__radio";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Toggle {
    Checkbox,
    Switch { show_state: bool },
}

struct ToggleParts {
    id: String,
    label: String,
    checked: Signal<bool>,
    on_change: Callback<bool>,
    help: Option<String>,
    error: Signal<Option<String>>,
    disabled: Signal<bool>,
    name: Option<String>,
    value: Option<String>,
}

fn toggle(kind: Toggle, parts: ToggleParts) -> impl IntoView {
    let ToggleParts {
        id,
        label,
        checked,
        on_change,
        help,
        error,
        disabled,
        name,
        value,
    } = parts;
    let invalid = Signal::derive(move || present(error.get()).is_some());
    let has_help = help.is_some();
    let described = {
        let id = id.clone();
        move || described_by(&id, has_help, invalid.get())
    };
    let is_switch = matches!(kind, Toggle::Switch { .. });
    let show_state = matches!(kind, Toggle::Switch { show_state: true });
    let class = match kind {
        Toggle::Checkbox => "vk-ui-choice flex flex-col gap-vk-1 [min-inline-size:0]",
        Toggle::Switch { .. } => {
            "vk-ui-choice vk-ui-choice--switch flex flex-col gap-vk-1 [min-inline-size:0]"
        }
    };
    view! {
        <div class=class data-invalid=move || invalid.get().then_some("true")>
            <label class=CHOICE_TARGET_CLASS>
                <input
                    type="checkbox"
                    name=name
                    value=value
                    id=id.clone()
                    class=CHOICE_INPUT_CLASS
                    role=is_switch.then_some("switch")
                    checked=checked.get_untracked()
                    prop:checked=move || checked.get()
                    disabled=move || disabled.get()
                    aria-invalid=move || invalid.get().then_some("true")
                    aria-describedby=described
                    on:change=move |ev| {
                        on_change.run(event_target_checked(&ev));
                        resync_checked(&ev, checked.get_untracked());
                    }
                />
                <span class=CHOICE_LABEL_CLASS>{label}</span>
                {show_state.then(|| view! {
                    <span class="vk-ui-choice__state" aria-hidden="true">
                        {move || if checked.get() { "Bật" } else { "Tắt" }}
                    </span>
                })}
            </label>
            {messages(id, Signal::stored(help), error)}
        </div>
    }
}

/// A checkbox whose box and label are one target with one handler.
#[component]
pub fn Checkbox(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] checked: Signal<bool>,
    #[prop(into)] on_change: Callback<bool>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// Native HTML form identity; absent for host-controlled non-form uses.
    #[prop(optional, into)]
    name: Option<String>,
    #[prop(optional, into)] value: Option<String>,
) -> impl IntoView {
    toggle(
        Toggle::Checkbox,
        ToggleParts {
            id,
            label,
            checked,
            on_change,
            help,
            error,
            disabled,
            name,
            value,
        },
    )
}

/// An on/off switch (`role="switch"`), with an optional visible Bật/Tắt state label.
#[component]
pub fn Switch(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    #[prop(into)] checked: Signal<bool>,
    #[prop(into)] on_change: Callback<bool>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(default = true)] show_state: bool,
) -> impl IntoView {
    toggle(
        Toggle::Switch { show_state },
        ToggleParts {
            id,
            label,
            checked,
            on_change,
            help,
            error: Signal::default(),
            disabled,
            name: None,
            value: None,
        },
    )
}

/// RadioGroup presentation. Each keeps native radios in a fieldset with a legend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum RadioVariant {
    /// A vertical list of radios.
    #[default]
    Standard,
    /// A row of tiles for two or three short options, matching Giao diện. The legend and help sit
    /// before the tiles, which move under them when the group is narrower than 35rem (this also
    /// covers enlarged text). Each tile keeps its option icon; the chosen one adds a check.
    Segmented,
    /// Full-width tiles joined into one shape, for options that need a sentence each
    /// ([`ChoiceOption::with_detail`]). The chosen tile takes the selected colour and keeps its shape.
    Tiles,
}

/// One of several options, as a native radio group in a fieldset. Each radio has the id
/// `{id}-{value}` so a host can restore focus to a specific option.
#[component]
pub fn RadioGroup(
    #[prop(into)] id: String,
    #[prop(into)] legend: String,
    /// Keeps the legend for assistive technology only, when a title right above already says it.
    #[prop(optional)]
    legend_hidden: bool,
    options: Vec<ChoiceOption>,
    #[prop(into)] value: Signal<Option<String>>,
    #[prop(into)] on_change: Callback<String>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional)] required: bool,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(optional)] variant: RadioVariant,
    /// Extra description ids owned by the host, appended after help and error.
    #[prop(optional, into, name = "described_by")]
    extra_described: Signal<Option<String>>,
    /// Host content after help, such as a reason the group is disabled. Segmented groups keep
    /// it with the legend; give it an id and pass that id in `described_by`.
    #[prop(optional)]
    children: Option<Children>,
) -> impl IntoView {
    let invalid = Signal::derive(move || present(error.get()).is_some());
    let has_help = help.is_some();
    let described = {
        let id = id.clone();
        move || {
            let own = described_by(&id, has_help, invalid.get());
            match (own, extra_described.get()) {
                (Some(own), Some(extra)) => Some(format!("{own} {extra}")),
                (own, extra) => own.or(extra),
            }
        }
    };
    let segmented = variant == RadioVariant::Segmented;
    let tiles = variant == RadioVariant::Tiles;
    let name = id.clone();
    let group_id = id.clone();
    let options = options
        .into_iter()
        .map(|option| {
            let current = option.value.clone();
            let picked = option.value.clone();
            let off = option.disabled;
            let input_id = format!("{id}-{}", option.value);
            let initially = value.with_untracked(|v| v.as_deref() == Some(current.as_str()));
            let selected = move || value.with(|v| v.as_deref() == Some(current.as_str()));
            let icon = option.icon;
            // Segmented tiles keep the option icon first and show a check after the label when
            // chosen, like Giao diện; the check is reserved so the label never shifts.
            let lead = segmented
                .then_some(icon)
                .flatten()
                .map(|name| view! {
                    <span class="vk-ui-segmented__icon" aria-hidden="true"><Icon name size=IconSize::Small /></span>
                });
            let detail = tiles.then_some(option.detail).flatten();
            let detail_id = detail.as_ref().map(|_| format!("{input_id}-detail"));
            let target = tiles.then(|| input_id.clone());
            // The sentence describes the radio; hidden here, it stays out of the radio's name.
            let detail = detail.zip(detail_id.clone()).map(|(text, id)| view! {
                <span class="vk-ui-tile__detail" id=id aria-hidden="true">{text}</span>
            });
            let check = segmented.then(|| view! {
                <span class="vk-ui-segmented__check" aria-hidden="true"><Icon name=IconName::Check size=IconSize::Small /></span>
            });
            view! {
                <label
                    class=match variant {
                        RadioVariant::Standard => CHOICE_TARGET_CLASS,
                        RadioVariant::Segmented => SEGMENT_TARGET_CLASS,
                        RadioVariant::Tiles => TILE_TARGET_CLASS,
                    }
                    for=target
                >
                    <input
                        type="radio"
                        class=if tiles { TILE_INPUT_CLASS } else { CHOICE_INPUT_CLASS }
                        id=input_id
                        aria-describedby=detail_id
                        name=name.clone()
                        value=option.value
                        checked=initially
                        prop:checked=selected.clone()
                        disabled=move || off || disabled.get()
                        on:change={
                            let group = id.clone();
                            move |ev| {
                                on_change.run(picked.clone());
                                let kept = selected();
                                resync_checked(&ev, kept);
                                if !kept && let Some(current) = value.get_untracked() {
                                    recheck_radio(&format!("{group}-{current}"));
                                }
                            }
                        }
                    />
                    {lead}
                    <span class=CHOICE_LABEL_CLASS>{option.label}</span>
                    {detail}
                    {check}
                </label>
            }
        })
        .collect_view();
    let options = if segmented {
        view! { <div class="vk-ui-segmented">{options}</div> }.into_any()
    } else if tiles {
        view! { <div class="vk-ui-tiles">{options}</div> }.into_any()
    } else {
        options.into_any()
    };
    view! {
        <fieldset
            class=if segmented {
                "vk-ui-group vk-ui-group--segmented [min-inline-size:0] m-0 p-0 [border:0]"
            } else {
                "vk-ui-group flex [min-inline-size:0] m-0 p-0 [border:0]"
            }
            id=group_id
            role="radiogroup"
            aria-required=required.then_some("true")
            aria-invalid=move || invalid.get().then_some("true")
            aria-describedby=described
            data-invalid=move || invalid.get().then_some("true")
        >
            <legend class=if legend_hidden { "vk-ui-visually-hidden" } else { "vk-ui-field__label" }>
                {legend}{required_mark(required)}
            </legend>
            {options}
            {messages(id, Signal::stored(help), error)}
            {children.map(|children| view! { <div class="vk-ui-group__note">{children()}</div> })}
        </fieldset>
    }
}

/// A native option for a group with rich, reactive labels. Give siblings the
/// same name and an accessible group label. Activation includes reselecting
/// the current value (for example to confirm a temporary default).
#[component]
pub fn RadioOption(
    #[prop(into)] name: String,
    #[prop(into)] value: String,
    #[prop(into)] selected: Signal<bool>,
    #[prop(into)] on_select: Callback<()>,
    children: Children,
) -> impl IntoView {
    view! {
        <label class="relative">
            <input type="radio" name=name value=value class="absolute inset-0 m-0 size-full cursor-pointer opacity-0"
                checked=selected.get_untracked() prop:checked=selected
                on:click=move |_| on_select.run(()) />
            {children()}
        </label>
    }
}

/// A radio button with caller-provided visual content. The surrounding group owns focus
/// movement and the checked value. Its label is independent of the rendered artwork.
#[component]
pub fn RadioTile(
    #[prop(into)] value: String,
    #[prop(into)] label: String,
    #[prop(into)] selected: Signal<bool>,
    #[prop(into)] focusable: Signal<bool>,
    #[prop(optional, into)] disabled: Signal<bool>,
    #[prop(into)] on_select: Callback<()>,
    #[prop(optional, into)] on_focus: Option<Callback<()>>,
    children: Children,
) -> impl IntoView {
    view! {
        <button type="button" role="radio" class="vk-ui-radio-tile"
            value=value data-label=label.clone() aria-label=label
            aria-checked=move || selected.get().to_string()
            tabindex=move || if focusable.get() { 0 } else { -1 }
            disabled=move || disabled.get()
            on:focus=move |_| {
                if let Some(on_focus) = on_focus { on_focus.run(()); }
            }
            on:click=move |_| on_select.run(())>
            {children()}
        </button>
    }
}

/// Native select geometry. This is presentation only; format/capability policy belongs to hosts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectVariant {
    /// Fixed CSS pixels: 18px icon, 12px inline-end inset, 38px reserved for trailing content.
    #[default]
    Standard,
    /// Fixed CSS pixels: 16px icon, 16px inline-end inset, 16px inline-start and 40px inline-end
    /// padding (8px between content and icon).
    Inset16,
    /// Tonal control with a leading value icon and a progressively enhanced native picker.
    /// Browsers without customizable selects retain their native text options and behavior.
    IconTonal,
    /// Transparent background with a bottom underline indicator and native chevron.
    Underline,
}

/// A native `<select>`. The empty placeholder option means "no value" (`None`); it cannot be
/// chosen again once a required field has a value.
#[component]
pub fn Select(
    #[prop(into)] id: String,
    #[prop(into)] label: String,
    options: Vec<ChoiceOption>,
    #[prop(into)] value: Signal<Option<String>>,
    #[prop(into)] on_change: Callback<Option<String>>,
    #[prop(optional, into)] placeholder: Option<String>,
    #[prop(optional, into)] help: Option<String>,
    #[prop(optional, into)] error: Signal<Option<String>>,
    #[prop(optional)] required: bool,
    #[prop(optional)] variant: SelectVariant,
    #[prop(optional, into)] disabled: Signal<bool>,
    /// Lay out the label and control on one row when their contents fit.
    #[prop(optional)]
    inline: bool,
) -> impl IntoView {
    let invalid = Signal::derive(move || present(error.get()).is_some());
    let has_help = help.is_some();
    let described = {
        let id = id.clone();
        move || described_by(&id, has_help, invalid.get())
    };
    let initial = value.get_untracked();
    let icon_tonal = variant == SelectVariant::IconTonal;
    let show_placeholder = !icon_tonal || initial.is_none() || placeholder.is_some();
    let icons = StoredValue::new(
        options
            .iter()
            .filter_map(|option| option.icon.map(|icon| (option.value.clone(), icon)))
            .collect::<Vec<_>>(),
    );
    let selected_icon = move || {
        icons.with_value(|icons| {
            value.with(|current| {
                icons
                    .iter()
                    .find_map(|(key, icon)| (current.as_ref() == Some(key)).then_some(*icon))
            })
        })
    };
    // Render text-only options in SSR. Browsers with the legacy select parser can hydrate
    // that same tree. Once mounted, supported pickers can display DOM children in each option.
    let mounted = RwSignal::new(false);
    if icon_tonal {
        Effect::new(move |_| mounted.set(true));
    }
    view! {
        <div class=if variant == SelectVariant::Underline { "vk-ui-field vk-ui-field--underline" } else { "vk-ui-field" }
            class=("flex-row", inline) class=("flex-wrap", inline)
            class=("items-center", inline) class=("gap-x-vk-3", inline)
            data-invalid=move || invalid.get().then_some("true")>
            <label class="vk-ui-field__label" class=("flex-[1_1_10rem]", inline)
                for=id.clone() id=format!("{id}-label")>
                {label}
                {required_mark(required)}
            </label>
            <div class="vk-ui-field__control vk-ui-field__control--select"
                class=("flex-[0_1_11rem]", inline) class=("min-w-[min(11rem,100%)]", inline)
                data-select-variant=match variant {
                    SelectVariant::Standard => None,
                    SelectVariant::Inset16 => Some("inset-16"),
                    SelectVariant::IconTonal => Some("icon-tonal"),
                    SelectVariant::Underline => Some("underline"),
                }
                data-value-icon=move || (icon_tonal && selected_icon().is_some()).then_some("true")
            >
                <select
                    id=id.clone()
                    class=match variant {
                        SelectVariant::Standard => "vk-ui-input vk-ui-select [padding-inline:12px_38px]",
                        SelectVariant::Inset16 => "vk-ui-input vk-ui-select [padding-inline:16px_40px]",
                        SelectVariant::IconTonal => "vk-ui-input vk-ui-select vk-ui-select--icon-tonal min-h-[48px]",
                        SelectVariant::Underline => "vk-ui-input vk-ui-select vk-ui-select--underline",
                    }
                    prop:value=move || value.get().unwrap_or_default()
                    disabled=move || disabled.get()
                    aria-invalid=move || invalid.get().then_some("true")
                    aria-required=required.then_some("true")
                    aria-describedby=described
                    on:change=move |ev| {
                        let picked = event_target_value(&ev);
                        on_change.run((!picked.is_empty()).then_some(picked));
                    }
                >
                    {show_placeholder.then(|| view! {
                        <option value="" disabled=required selected=initial.is_none()>
                            {placeholder.unwrap_or_else(|| "Chọn…".into())}
                        </option>
                    })}
                    {options
                        .into_iter()
                        .map(|o| {
                            let selected = initial.as_deref() == Some(o.value.as_str());
                            let icon = o.icon.filter(|_| icon_tonal);
                            view! {
                                <option value=o.value disabled=o.disabled selected=selected>
                                    {move || icon.filter(|_| mounted.get()).map(|name| view! {
                                        <Icon name size=IconSize::Small />
                                    })}
                                    {o.label}
                                </option>
                            }
                        })
                        .collect_view()}
                </select>
                {move || if icon_tonal { selected_icon() } else { None }.map(|name| view! {
                    <span class="vk-ui-select__value-icon pointer-events-none absolute start-vk-3 inline-flex"
                        aria-hidden="true"><Icon name size=IconSize::Small /></span>
                })}
                <Icon name=IconName::ExpandMore />
            </div>
            <div class=("basis-full", inline) class=("contents", !inline) class="empty:hidden">
                {messages(id, Signal::stored(help), error)}
            </div>
        </div>
    }
}

/// A caller-built error summary: announced when it appears, each item links to its field.
#[component]
pub fn FormSummary(
    #[prop(into)] title: String,
    /// `(field id, message)` in form order.
    #[prop(into)]
    items: Signal<Vec<(String, String)>>,
) -> impl IntoView {
    move || {
        let items = items.get();
        (!items.is_empty()).then(|| {
            let title = title.clone();
            view! {
                <div class="vk-ui-summary p-vk-4 [border-inline-start:4px_solid_var(--vk-error)] rounded-vk-md bg-vk-error-container text-vk-on-error-container [&_.vk-ui-link]:text-inherit" role="alert">
                    <p class="vk-ui-summary__title flex items-center gap-vk-2 m-0 mb-vk-2 font-vk-ui font-vk-role-label">
                        <Icon name=IconName::Error size=IconSize::Small />
                        <span>{title}</span>
                    </p>
                    <ul class="vk-ui-summary__items m-0 ps-vk-6">
                        {items
                            .into_iter()
                            .map(|(field, message)| {
                                let target = field.clone();
                                view! {
                                    <li>
                                        <a
                                            class="vk-ui-link"
                                            href=format!("#{field}")
                                            on:click=move |ev| focus_field(&ev, &target)
                                        >
                                            {message}
                                        </a>
                                    </li>
                                }
                            })
                            .collect_view()}
                    </ul>
                </div>
            }
        })
    }
}

/// Fragment links scroll but do not focus inputs; move focus to the field itself.
fn focus_field(ev: &leptos::ev::MouseEvent, id: &str) {
    use leptos::wasm_bindgen::JsCast;
    if let Some(field) = document()
        .get_element_by_id(id)
        .and_then(|e| e.dyn_into::<leptos::web_sys::HtmlElement>().ok())
    {
        ev.prevent_default();
        let _ = field.focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn search_bar_keeps_native_form_name_raw_unicode_and_clear_fallback() {
        let html = render(|| {
            view! {
            <form method="get" action="/">
                <SearchBar id="q" name="q" label="Tìm kiếm"
                    value=Signal::stored("  Đường & 0  ".to_string()) on_input=|_| {}
                    help="Tiêu đề, tác giả · tối đa 12 tác phẩm đã tải" clear_href=Signal::stored("/".to_owned()) clear_id="clear-q" />
            </form>
        }.into_any()
        });
        for needle in [
            "method=\"get\"",
            "name=\"q\"",
            "value=\"  Đường &amp; 0  \"",
            "for=\"q\"",
            "aria-describedby=\"q-help\"",
            "href=\"/\"",
            "id=\"clear-q\"",
            "aria-label=\"Xóa tìm kiếm\"",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        assert_eq!(html.matches("<input").count(), 1, "{html}");
        assert_eq!(html.matches("type=\"submit\"").count(), 1, "{html}");
        assert!(!html.contains("<input type=\"hidden\""), "{html}");
        let private = render(|| {
            view! {
                <SearchBar id="drafts" label="Tìm bản thảo"
                    value=Signal::stored("nháp".to_string()) on_input=|_| {} />
            }
            .into_any()
        });
        assert!(
            !private.contains("name=") && !private.contains("href="),
            "{private}"
        );
        assert!(
            private.contains("type=\"button\"") && private.contains("id=\"drafts-clear\""),
            "{private}"
        );
    }

    #[test]
    fn search_bar_supports_custom_placeholder_and_leading_slot() {
        let html = render(|| {
            view! {
                <SearchBar
                    id="q"
                    name="q"
                    label="Tìm theo tên hoặc tác giả"
                    placeholder="Tìm tác phẩm hoặc tác giả"
                    value=Signal::stored(String::new())
                    on_input=|_| {}
                    leading=move || view! { <span id="back-slot">"Quay lại"</span> }
                />
            }
            .into_any()
        });
        assert!(
            html.contains("placeholder=\"Tìm tác phẩm hoặc tác giả\""),
            "{html}"
        );
        assert!(
            html.contains(">Tìm theo tên hoặc tác giả</label>"),
            "{html}"
        );
        let shell_pos = html.find("vk-ui-search__shell").unwrap();
        let leading_pos = html.find("id=\"back-slot\"").unwrap();
        let submit_pos = html.find("type=\"submit\"").unwrap();
        assert!(
            shell_pos < leading_pos && leading_pos < submit_pos,
            "{html}"
        );

        let fallback = render(|| {
            view! {
                <SearchBar
                    id="q-default"
                    label="Tìm kiếm"
                    value=Signal::stored(String::new())
                    on_input=|_| {}
                />
            }
            .into_any()
        });
        assert!(fallback.contains("placeholder=\"Tìm kiếm\""), "{fallback}");
    }

    #[test]
    fn search_bar_can_end_with_its_only_submit_button() {
        for text in ["", "mưa"] {
            let html = render(move || {
                view! {
                    <SearchBar
                        id="q"
                        label="Tìm kiếm"
                        value=Signal::stored(text.to_owned())
                        on_input=|_| {}
                        submit_at_end=true
                    />
                }
                .into_any()
            });
            assert_eq!(html.matches("type=\"submit\"").count(), 1, "{html}");
            let submit = html.find("type=\"submit\"").unwrap();
            assert!(html.find("<input").unwrap() < submit, "{html}");
            match html.find("id=\"q-clear\"") {
                Some(clear) => assert!(!text.is_empty() && clear < submit, "{html}"),
                None => assert!(text.is_empty(), "{html}"),
            }
        }
    }

    /// #1367 AC-02: a prop the component ignores would still compile at the call site.
    /// `submit_at_end` only moves the button (see above); browser checks cover the callbacks.
    #[test]
    fn every_search_prop_reaches_the_markup() {
        macro_rules! shows {
            ($component:ident, $text:literal, $needle:literal, $($prop:tt)*) => {{
                let value = || Signal::stored($text.to_owned());
                let without = render(move || {
                    view! { <$component id="q" label="Tìm" value=value() on_input=|_| {} /> }
                        .into_any()
                });
                let with = render(move || {
                    view! { <$component id="q" label="Tìm" value=value() on_input=|_| {} $($prop)* /> }
                        .into_any()
                });
                assert!(!without.contains($needle), "{} in {without}", $needle);
                assert!(with.contains($needle), "{} in {with}", $needle);
            }};
        }

        shows!(SearchField, "", "id=\"q-help\"", help = "Theo tên");
        shows!(SearchField, "", " readonly", mode = FieldMode::ReadOnly);
        shows!(SearchField, "", "placeholder=\"Tên\"", placeholder = "Tên");
        shows!(
            SearchField,
            "",
            "vk-ui-field--underline",
            variant = SearchVariant::Underline
        );
        shows!(SearchField, "", "name=\"q\"", name = "q");
        shows!(
            SearchField,
            "",
            "id=\"q-clear\"",
            clear_available = Signal::stored(true)
        );
        shows!(SearchField, "mưa", "id=\"wipe\"", clear_id = "wipe");

        shows!(SearchBar, "", "id=\"q-help\"", help = "Theo tên");
        shows!(SearchBar, "", " readonly", mode = FieldMode::ReadOnly);
        shows!(SearchBar, "", "placeholder=\"Tên\"", placeholder = "Tên");
        shows!(
            SearchBar,
            "",
            ">Tên ngắn</span>",
            compact_placeholder = "Tên ngắn"
        );
        shows!(SearchBar, "", "name=\"q\"", name = "q");
        shows!(
            SearchBar,
            "",
            "id=\"q-clear\"",
            clear_available = Signal::stored(true)
        );
        shows!(SearchBar, "mưa", "id=\"wipe\"", clear_id = "wipe");
        shows!(
            SearchBar,
            "mưa",
            "href=\"/tim\"",
            clear_href = Signal::stored("/tim".to_owned())
        );
        shows!(
            SearchBar,
            "",
            "id=\"back\"",
            leading = || view! { <span id="back"></span> }
        );
    }

    #[test]
    fn every_search_field_asks_for_a_search_key_and_no_spelling_marks() {
        let empty = || Signal::stored(String::new());
        let field = |variant| {
            render(move || {
                view! { <SearchField id="q" label="Tìm" variant value=empty() on_input=|_| {} /> }
                    .into_any()
            })
        };
        for html in [
            field(SearchVariant::Field),
            field(SearchVariant::Underline),
            render(move || {
                view! { <SearchBar id="q" label="Tìm" value=empty() on_input=|_| {} /> }.into_any()
            }),
        ] {
            for needle in ["enterkeyhint=\"search\"", "spellcheck=\"false\""] {
                assert_eq!(html.matches(needle).count(), 1, "{needle} in {html}");
            }
        }
        let plain = render(|| {
            view! {
                <TextField id="t" label="Tên" value=Signal::stored(String::new()) on_input=|_| {} />
            }
            .into_any()
        });
        assert!(
            !plain.contains("enterkeyhint")
                && !plain.contains("spellcheck")
                && !plain.contains("autocapitalize")
                && !plain.contains("autocorrect"),
            "{plain}"
        );
    }

    #[test]
    fn text_field_passes_identifier_input_hints_when_requested() {
        let html = render(|| {
            view! {
                <TextField
                    id="email"
                    label="Email"
                    value=Signal::stored(String::new())
                    on_input=|_| {}
                    inputmode="email"
                    autocapitalize="none"
                    autocorrect="off"
                    spellcheck="false"
                />
            }
            .into_any()
        });
        for needle in [
            "inputmode=\"email\"",
            "autocapitalize=\"none\"",
            "autocorrect=\"off\"",
            "spellcheck=\"false\"",
        ] {
            assert_eq!(html.matches(needle).count(), 1, "{needle} in {html}");
        }
    }

    #[test]
    fn text_fields_link_label_help_and_error_without_touching_the_value() {
        let html = render(|| {
            view! {
                <TextField
                    id="title"
                    label="Tiêu đề"
                    value=Signal::stored("  0 ".to_string())
                    on_input=|_| {}
                    help="Có thể sửa sau."
                    error=Signal::stored(Some("Cần tiêu đề".to_string()))
                    required=true
                />
            }
            .into_any()
        });
        for needle in [
            "for=\"title\"",
            "id=\"title\"",
            "value=\"  0 \"",
            "(bắt buộc)",
            "aria-required=\"true\"",
            "aria-invalid=\"true\"",
            "aria-describedby=\"title-help title-error\"",
            "id=\"title-help\"",
            "id=\"title-error\"",
        ] {
            assert!(html.contains(needle), "{needle} in {html}");
        }
        assert!(
            !html.contains(" required"),
            "no native validation UI: {html}"
        );
    }

    #[test]
    fn blank_errors_are_not_invalid_and_modes_differ() {
        let html = render(|| {
            view! {
                <TextField
                    id="a"
                    label="A"
                    value=Signal::stored(String::new())
                    on_input=|_| {}
                    error=Signal::stored(Some("   ".to_string()))
                    mode=FieldMode::ReadOnly
                />
            }
            .into_any()
        });
        assert!(
            !html.contains("aria-invalid") && !html.contains("a-error"),
            "{html}"
        );
        assert!(
            html.contains("readonly") && !html.contains("disabled"),
            "{html}"
        );
        let html = render(|| {
            view! {
                <TextArea
                    id="b"
                    label="B"
                    value=Signal::stored("dòng 1\n\n  dòng 3".to_string())
                    on_input=|_| {}
                    mode=FieldMode::Disabled
                />
            }
            .into_any()
        });
        assert!(html.contains("dòng 1\n\n  dòng 3"), "verbatim: {html}");
        assert!(
            html.contains("disabled") && !html.contains("readonly"),
            "{html}"
        );
    }

    #[test]
    fn choices_are_single_targets_and_selects_are_native() {
        let html = render(|| {
            view! {
                <Checkbox id="c" label="Đồng ý" checked=Signal::stored(true) on_change=|_| {} />
            }
            .into_any()
        });
        assert_eq!(html.matches("<label").count(), 1, "{html}");
        assert!(
            html.contains("checked") && html.contains("type=\"checkbox\""),
            "{html}"
        );
        let html = render(|| {
            view! { <Switch id="s" label="Thông báo" checked=Signal::stored(false) on_change=|_| {} /> }
                .into_any()
        });
        assert!(
            html.contains("role=\"switch\"") && html.contains("Tắt"),
            "{html}"
        );
        let html = render(|| {
            view! {
                <Switch
                    id="s-quiet"
                    label="Công khai"
                    checked=Signal::stored(false)
                    show_state=false
                    on_change=|_| {}
                />
            }
            .into_any()
        });
        assert!(
            html.contains("role=\"switch\"")
                && !html.contains("vk-ui-choice__state")
                && !html.contains("Tắt")
                && !html.contains("Bật"),
            "{html}"
        );
        let html = render(|| {
            view! {
                <RadioGroup
                    id="r"
                    legend="Thể loại"
                    options=vec![ChoiceOption::new("tho", "Thơ"), ChoiceOption::new("van", "Văn xuôi")]
                    value=Signal::stored(Some("van".to_string()))
                    on_change=|_| {}
                    required=true
                />
            }
            .into_any()
        });
        assert!(
            html.contains("<fieldset") && html.contains("<legend"),
            "{html}"
        );
        assert_eq!(html.matches("name=\"r\"").count(), 2, "{html}");
        let html = render(|| {
            view! {
                <Select
                    id="g"
                    label="Thể loại"
                    options=vec![ChoiceOption::new("tho", "Thơ")]
                    value=Signal::stored(None::<String>)
                    on_change=|_| {}
                />
            }
            .into_any()
        });
        assert!(html.contains("<select") && html.contains("Chọn…"), "{html}");
    }

    #[test]
    fn a_growing_area_can_drop_the_cap_other_areas_keep() {
        let html = render(|| {
            view! {
            <TextArea id="title" label="Tiêu đề"
                rows=1 grow=true grow_unbounded=true value=Signal::stored("Mưa".to_owned()) on_input=|_| {} />
            <TextArea id="comment" label="Nhận xét" rows=1 grow=true
                value=Signal::stored(String::new()) on_input=|_| {} />
        }.into_any()
        });
        assert_eq!(html.matches("<textarea").count(), 2, "{html}");
        assert_eq!(html.matches("max-h-[8lh]").count(), 1, "{html}");
    }

    #[test]
    fn host_actions_follow_the_input_and_keep_their_space_while_absent() {
        let field = |filled: bool| {
            render(move || {
                view! {
                    <TextField id="name" label="Bút danh" value=String::from("Lam Khê")
                        on_input=|_: TextInput| {} variant=FieldVariant::Underline
                        actions=move || filled.then(|| view! { <IconButton icon=IconName::Check label="Lưu bút danh" /> }) />
                    <TextArea id="bio" label="Giới thiệu" value=String::new()
                        on_input=|_: TextInput| {} variant=FieldVariant::Underline
                        actions=move || filled.then(|| view! { <IconButton icon=IconName::Check label="Lưu giới thiệu" /> }) />
                }
                .into_any()
            })
        };
        let filled = field(true);
        assert_eq!(
            filled.matches(r#"data-actions="true""#).count(),
            2,
            "{filled}"
        );
        for (input, action) in [
            (r#"id="name""#, r#"aria-label="Lưu bút danh""#),
            ("<textarea", r#"aria-label="Lưu giới thiệu""#),
        ] {
            assert!(filled.find(input) < filled.find(action), "{filled}");
        }
        let empty = field(false);
        assert_eq!(
            empty.matches(r#"data-actions="true""#).count(),
            2,
            "{empty}"
        );
        assert!(!empty.contains("<button"), "{empty}");
        let plain = render(|| {
            view! { <TextField id="name" label="Bút danh" value=String::new() on_input=|_: TextInput| {} /> }
            .into_any()
        });
        assert!(
            !plain.contains("data-actions") && !plain.contains("vk-ui-field__actions"),
            "{plain}"
        );
    }

    #[test]
    fn floating_fields_keep_native_form_identity_and_disabled_explanation() {
        let html = render(|| {
            view! {
                <TextField id="draft-title" name="title" label="Tên bản thảo" max_length=200
                    variant=FieldVariant::FloatingTonal value=Signal::stored("Mùa mưa".to_string())
                    autocomplete="name" on_input=|_| {} help="Có thể sửa sau."
                    error=Signal::stored(Some("Lỗi nhập".to_string())) />
            }
            .into_any()
        });
        assert_eq!(html.matches("<input").count(), 1, "{html}");
        assert_eq!(html.matches("<label").count(), 1, "{html}");
        for expected in [
            "vk-ui-field--floating",
            "name=\"title\"",
            "maxlength=\"200\"",
            "for=\"draft-title\"",
            "value=\"Mùa mưa\"",
            "autocomplete=\"name\"",
            "aria-describedby=\"draft-title-help draft-title-error\"",
        ] {
            assert!(html.contains(expected), "{expected} in {html}");
        }
        let disabled = render(|| {
            view! {
                <TextField id="disabled" label="Tên" variant=FieldVariant::FloatingTonal
                    value=Signal::stored(String::new()) on_input=|_| {} mode=FieldMode::Disabled />
            }
            .into_any()
        });
        assert!(
            disabled.contains("aria-describedby=\"disabled-help\""),
            "{disabled}"
        );
        assert!(disabled.contains("Tính năng chưa khả dụng."), "{disabled}");
    }

    #[test]
    fn text_field_reads_host_context_before_its_own_messages() {
        let html = render(|| {
            view! {
                <TextField id="pen" label="Bút danh" variant=FieldVariant::FloatingTonal
                    described_by=Some("pen-note".to_owned()) value=Signal::stored(String::new())
                    required=true native_required=true on_input=|_| {}
                    error=Signal::stored(Some("Lỗi nhập".to_string())) />
            }
            .into_any()
        });
        assert!(
            html.contains("aria-describedby=\"pen-note pen-error\""),
            "{html}"
        );
        assert!(html.contains(" required"), "{html}");
        assert!(!html.contains("vk-ui-field__help"), "{html}");
    }

    #[test]
    fn password_field_renders_one_masked_native_control_without_a_value_attribute() {
        let html = render(|| {
            view! {
                <TextField id="p" name="password" label="Mật khẩu" autocomplete="new-password"
                    kind=TextKind::Password variant=FieldVariant::FloatingTonal reveal_password=true
                    value=Signal::stored("fixture-secret".to_owned()) on_input=|_| {} />
            }
            .into_any()
        });
        assert_eq!(html.matches("<input").count(), 1);
        for part in [
            "type=\"password\"",
            "name=\"password\"",
            "autocomplete=\"new-password\"",
            "type=\"button\"",
            "aria-pressed=\"false\"",
        ] {
            assert!(html.contains(part), "{part} in {html}");
        }
        assert!(!html.contains("fixture-secret"));
        assert!(!html.contains("maxlength"));
    }

    #[test]
    fn password_mode_updates_reveal_and_default_help_after_construction() {
        for (initial, updated) in [
            (FieldMode::Editable, FieldMode::Disabled),
            (FieldMode::Disabled, FieldMode::ReadOnly),
            (FieldMode::ReadOnly, FieldMode::Editable),
        ] {
            let html = render(move || {
                let mode = RwSignal::new(initial);
                let field = view! {
                    <TextField id="password" label="Mật khẩu" kind=TextKind::Password
                        mode=mode reveal_password=true value=Signal::stored(String::new())
                        on_input=|_| {} />
                };
                mode.set(updated);
                field.into_any()
            });
            let disabled = updated == FieldMode::Disabled;
            assert_eq!(html.contains("id=\"password-reveal\""), !disabled, "{html}");
            assert_eq!(html.contains("data-reveal=\"true\""), !disabled, "{html}");
            assert_eq!(html.contains("id=\"password-help\""), disabled, "{html}");
            assert_eq!(
                html.contains("aria-describedby=\"password-help\""),
                disabled,
                "{html}"
            );
            assert_eq!(
                html.contains("readonly"),
                updated == FieldMode::ReadOnly,
                "{html}"
            );
        }
    }

    #[test]
    fn summaries_render_only_with_items() {
        let empty = render(|| {
            view! { <FormSummary title="Cần sửa" items=Signal::stored(Vec::<(String, String)>::new()) /> }
                .into_any()
        });
        assert!(!empty.contains("role=\"alert\""), "{empty}");
        let html = render(|| {
            view! {
                <FormSummary
                    title="Cần sửa 1 mục"
                    items=Signal::stored(vec![("title".to_string(), "Cần tiêu đề".to_string())])
                />
            }
            .into_any()
        });
        assert!(
            html.contains("role=\"alert\"") && html.contains("href=\"#title\""),
            "{html}"
        );
    }
}

/// Pair a new password with the verified email without adding another edit or tab stop.
/// Password managers need a real email input immediately before the password control.
#[component]
pub fn PasswordManagerEmail(#[prop(into)] value: Signal<String>) -> impl IntoView {
    view! {
        <input
            type="email"
            name="email"
            autocomplete="username"
            value=move || value.get()
            readonly
            tabindex="-1"
            aria-hidden="true"
            class="vk-ui-visually-hidden"
        />
    }
}

/// Native GET/POST plumbing. A hidden field has no visual or interactive counterpart in CMP.
/// Its value is never a trusted identity or authority; the receiving application validates it.
#[component]
pub fn HiddenField(
    /// Omit the name for an autocomplete hint that must not participate in form submission.
    #[prop(optional, into)]
    name: Option<String>,
    #[prop(into)] value: Signal<String>,
    #[prop(optional, into)] autocomplete: Option<String>,
) -> impl IntoView {
    view! { <input type="hidden" name=name value=move || value.get() autocomplete=autocomplete /> }
}

#[cfg(test)]
mod segmented_tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn password_manager_email_is_read_only_and_outside_the_tab_order() {
        let html = render(|| {
            view! { <PasswordManagerEmail value=Signal::stored("a@example.test".to_owned()) /> }
                .into_any()
        });
        assert_eq!(html.matches("<input").count(), 1, "{html}");
        for attr in [
            r#"type="email""#,
            r#"name="email""#,
            r#"autocomplete="username""#,
            r#"value="a@example.test""#,
            "readonly",
            r#"tabindex="-1""#,
            r#"aria-hidden="true""#,
            "vk-ui-visually-hidden",
        ] {
            assert!(html.contains(attr), "{attr}: {html}");
        }
    }

    fn audience(disabled: bool) -> String {
        render(move || {
            view! {
                <RadioGroup
                    id="aud"
                    legend="Ai xem được"
                    options=vec![
                        ChoiceOption::new("everyone", "Công khai").with_icon(IconName::Public),
                        ChoiceOption::new("self", "Chỉ mình tôi").with_icon(IconName::Lock),
                    ]
                    value=Signal::stored(Some("self".to_string()))
                    on_change=|_| {}
                    help="Mô tả"
                    described_by=Signal::stored(disabled.then(|| "aud-lock".to_string()))
                    disabled=disabled
                    variant=RadioVariant::Segmented
                >
                    <span id="aud-lock">"Đã khóa"</span>
                </RadioGroup>
            }
            .into_any()
        })
    }

    #[test]
    fn radio_option_keeps_native_selection_and_language_of_its_label() {
        let html = render(|| {
            view! {
                <RadioOption name="locale" value="vi" selected=Signal::stored(true) on_select=|_| {}>
                    <span lang="vi">"Tiếng Việt"</span>
                </RadioOption>
            }
            .into_any()
        });
        for needle in [
            "<label",
            r#"type="radio""#,
            r#"name="locale""#,
            r#"value="vi""#,
            "checked",
            r#"lang="vi""#,
            "Tiếng Việt",
        ] {
            assert!(html.contains(needle), "{needle}: {html}");
        }
    }

    #[test]
    fn segmented_keeps_native_radios_with_ids_legend_and_selected_check() {
        let html = audience(false);
        for needle in [
            "<fieldset",
            "vk-ui-group--segmented",
            "<legend",
            "Ai xem được",
            "class=\"vk-ui-segmented\"",
            "id=\"aud-everyone\"",
            "id=\"aud-self\"",
            "aria-describedby=\"aud-help\"",
            "data-icon=\"public-outline\"",
            "data-icon=\"check\"",
        ] {
            assert!(html.contains(needle), "{needle}: {html}");
        }
        // Every tile keeps its own icon first; the check is reserved on each tile and shown by CSS.
        assert!(html.contains("data-icon=\"lock-outline\""), "{html}");
        assert_eq!(html.matches("vk-ui-segmented__check").count(), 2, "{html}");
        let lock = html.find("data-icon=\"lock-outline\"").unwrap();
        let label = html.find("Chỉ mình tôi").unwrap();
        assert!(lock < label, "lock leads its label: {html}");
        assert_eq!(html.matches("type=\"radio\"").count(), 2, "{html}");
        assert!(!html.contains("disabled"), "{html}");
    }

    fn modes(legend_hidden: bool, disabled: bool) -> String {
        render(move || {
            view! {
                <RadioGroup
                    id="mode"
                    legend="Chế độ"
                    legend_hidden
                    options=vec![
                        ChoiceOption::new("ai", "AI").with_detail("AI quyết định."),
                        ChoiceOption::new("human", "Thủ công"),
                    ]
                    value=Signal::stored(Some("ai".to_string()))
                    on_change=|_| {}
                    disabled
                    variant=RadioVariant::Tiles
                />
            }
            .into_any()
        })
    }

    #[test]
    fn tiles_describe_each_native_radio_by_its_own_sentence() {
        let html = modes(true, false);
        for needle in [
            "class=\"vk-ui-tiles\"",
            "<legend class=\"vk-ui-visually-hidden\"",
            "for=\"mode-ai\"",
            "aria-describedby=\"mode-ai-detail\"",
            "id=\"mode-ai-detail\" aria-hidden=\"true\"",
            "AI quyết định.",
        ] {
            assert!(html.contains(needle), "{needle}: {html}");
        }
        assert_eq!(html.matches("type=\"radio\"").count(), 2, "{html}");
        // An option without a sentence points at nothing.
        assert!(!html.contains("mode-human-detail"), "{html}");
        assert!(!html.contains("disabled"), "{html}");

        let html = modes(false, true);
        assert!(
            html.contains("<legend class=\"vk-ui-field__label\""),
            "{html}"
        );
        assert_eq!(html.matches("disabled").count(), 2, "{html}");
    }

    #[test]
    fn only_tiles_show_a_detail() {
        for variant in [RadioVariant::Standard, RadioVariant::Segmented] {
            let html = render(move || {
                view! {
                    <RadioGroup id="mode" legend="Chế độ" variant
                        options=vec![ChoiceOption::new("ai", "AI").with_detail("AI quyết định.")]
                        value=Signal::stored(None::<String>) on_change=|_| {} />
                }
                .into_any()
            });
            assert!(!html.contains("detail"), "{html}");
            assert!(!html.contains("AI quyết định."), "{html}");
        }
    }

    #[test]
    fn segmented_appends_host_description_and_disables_every_option() {
        let html = audience(true);
        assert!(
            html.contains("aria-describedby=\"aud-help aud-lock\""),
            "{html}"
        );
        assert!(html.contains("class=\"vk-ui-group__note\""), "{html}");
        assert_eq!(html.matches("disabled").count(), 2, "{html}");
    }
}

#[cfg(test)]
mod native_form_tests {
    use super::*;
    use crate::tests::render;
    #[test]
    fn an_autocomplete_hint_has_no_submission_name() {
        let html = render(|| {
            view! {
                <HiddenField autocomplete="username" value=Signal::stored("@minh".to_string()) />
            }
            .into_any()
        });
        assert!(html.contains(r#"autocomplete="username""#) && html.contains(r#"value="@minh""#));
        assert!(!html.contains(" name="));
    }

    #[test]
    fn native_get_fields_preserve_names_values_and_selected_state() {
        let html = render(|| {
            view! {
            <HiddenField name="q" value=Signal::stored("Đ & 100%".to_string()) />
            <Checkbox id="tag-test" label="Thơ" name="tag" value="thơ" checked=Signal::stored(true) on_change=|_| () />
        }.into_any()
        });
        assert!(
            html.contains("type=\"hidden\" name=\"q\" value=\"Đ &amp; 100%\""),
            "{html}"
        );
        assert!(
            html.contains("name=\"tag\"")
                && html.contains("value=\"thơ\"")
                && html.contains(" checked"),
            "{html}"
        );
    }
}

#[cfg(test)]
mod underline_tests {
    use super::*;
    use crate::tests::render;

    #[test]
    fn underline_text_and_area_keep_persistent_external_label_and_native_semantics() {
        let html = render(|| {
            view! {
                <TextField id="u-reason" label="Lý do" variant=FieldVariant::Underline
                    value=Signal::stored("Giá trị".to_string()) on_input=|_| {}
                    required=true help="Gợi ý" error=Signal::stored(Some("Lỗi".to_string())) />
                <TextArea id="u-area" label="Ghi chú" variant=FieldVariant::Underline
                    rows=3 grow=true mode=FieldMode::ReadOnly
                    value=Signal::stored("Dòng 1\nDòng 2".to_string()) on_input=|_| {} />
            }
            .into_any()
        });
        assert_eq!(html.matches("vk-ui-field--underline").count(), 2, "{html}");
        assert!(!html.contains("vk-ui-field--floating"), "{html}");
        let label_pos = html.find("for=\"u-reason\"").unwrap();
        let input_pos = html.find("id=\"u-reason\"").unwrap();
        assert!(
            label_pos < input_pos,
            "persistent label precedes input: {html}"
        );
        assert!(
            html.contains("aria-invalid=\"true\"")
                && html.contains("aria-required=\"true\"")
                && html.contains("aria-describedby=\"u-reason-help u-reason-error\""),
            "{html}"
        );
        assert!(
            html.contains("readonly") && html.contains("Dòng 1\nDòng 2"),
            "{html}"
        );
    }

    #[test]
    fn underline_search_and_select_preserve_clear_id_and_native_select() {
        let html = render(|| {
            view! {
                <SearchField id="u-search" label="Tìm thành viên" variant=SearchVariant::Underline
                    clear_available=Signal::stored(true) clear_id="u-search-clear"
                    value=Signal::stored(String::new()) on_input=|_| {} />
                <Select id="u-select" label="Thời hạn" variant=SelectVariant::Underline
                    options=vec![ChoiceOption::new("30d", "30 ngày")]
                    value=Signal::stored(Some("30d".to_string())) on_change=|_| {}
                    error=Signal::stored(Some("Chọn thời hạn".to_string())) />
            }
            .into_any()
        });
        assert_eq!(html.matches("vk-ui-field--underline").count(), 2, "{html}");
        assert!(html.contains("id=\"u-search-clear\""), "{html}");
        assert!(
            html.contains("data-select-variant=\"underline\"")
                && html.contains("vk-ui-select--underline")
                && html.contains("aria-invalid=\"true\""),
            "{html}"
        );
    }
}

#[cfg(test)]
mod composition_tests {
    use super::*;

    #[test]
    fn active_composition_always_stays_active_when_is_composing_is_true() {
        for active in [false, true] {
            for trusted in [false, true] {
                for input_type in ["insertCompositionText", "insertText", ""] {
                    assert!(composing_after_input_signal(
                        active,
                        InputSignal::Input {
                            is_composing: true,
                            input_type,
                            trusted,
                        },
                    ));
                }
            }
        }
    }

    #[test]
    fn composition_input_types_preserve_existing_state() {
        for active in [false, true] {
            for trusted in [false, true] {
                for input_type in ["insertCompositionText", "deleteCompositionText"] {
                    assert_eq!(
                        composing_after_input_signal(
                            active,
                            InputSignal::Input {
                                is_composing: false,
                                input_type,
                                trusted,
                            },
                        ),
                        active
                    );
                }
            }
        }
    }

    #[test]
    fn trusted_committed_input_clears_stuck_composition() {
        for input_type in [
            "insertText",
            "insertFromPaste",
            "insertFromComposition",
            "insertReplacementText",
            "deleteContentBackward",
            "",
        ] {
            assert!(!composing_after_input_signal(
                true,
                InputSignal::Input {
                    is_composing: false,
                    input_type,
                    trusted: true,
                },
            ));
        }
    }

    #[test]
    fn untrusted_events_never_clear_stuck_composition() {
        for input_type in ["insertText", "insertFromPaste", ""] {
            assert!(composing_after_input_signal(
                true,
                InputSignal::Input {
                    is_composing: false,
                    input_type,
                    trusted: false,
                },
            ));
        }
        assert!(composing_after_input_signal(
            true,
            InputSignal::Plain {
                trusted: false,
                autofilled: true,
            },
        ));
    }

    #[test]
    fn trusted_plain_event_clears_only_when_autofilled() {
        assert!(!composing_after_input_signal(
            true,
            InputSignal::Plain {
                trusted: true,
                autofilled: true,
            },
        ));
        assert!(composing_after_input_signal(
            true,
            InputSignal::Plain {
                trusted: true,
                autofilled: false,
            },
        ));
        assert!(!composing_after_input_signal(
            false,
            InputSignal::Plain {
                trusted: true,
                autofilled: false,
            },
        ));
    }
}
