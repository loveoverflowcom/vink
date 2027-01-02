//! Desk controls submit generation-bound edits to the existing document view.

use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, Icon, IconName, IconSize, PlainTooltip};

use super::controls::blocked;
use crate::editor::{BodySource, BodyState, OutlineItem, OutlineStatus};

type FormerTitle = RwSignal<Option<(u64, String)>>;

// Menu entries and chapter fields can be in a scrolled container. Native focus
// reveals the new target, including at 200% text and after moving a long chapter.
fn reveal_control(id: &str) {
    #[cfg(feature = "browser")]
    {
        use wasm_bindgen::JsCast;
        if let Some(control) = document()
            .get_element_by_id(id)
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = control.focus();
        }
    }
    #[cfg(not(feature = "browser"))]
    let _ = id;
}

fn line_label(level: u8, first: bool) -> (&'static str, &'static str) {
    match level {
        0 => ("Đoạn văn", "Đoạn"),
        1 if first => ("Tên tác phẩm", "Tên"),
        1 => ("Tiêu đề 1", "H1"),
        2 => ("Chương / Phần", "Chương"),
        3 => ("Mục", "Mục"),
        4 => ("Mục nhỏ", "M.nhỏ"),
        5 => ("Tiêu đề 5", "H5"),
        6 => ("Tiêu đề 6", "H6"),
        _ => ("Nhiều kiểu", "Nhiều kiểu"),
    }
}

fn previous_title(body: BodySource, former: FormerTitle) -> Option<String> {
    former.get().and_then(|(generation, name)| {
        body.outline
            .with(|s| (s.generation == generation && s.title.is_empty()).then_some(name))
    })
}

#[component]
pub(super) fn LineStyle(
    body: BodySource,
    open: RwSignal<bool>,
    former_title: FormerTitle,
) -> impl IntoView {
    let current = Memo::new(move |_| body.outline.with(|s| (s.line_level, s.title_position)));
    let label = move || line_label(current.get().0, current.get().1);
    let expanded = RwSignal::new(false);
    let active = RwSignal::new(0u8);
    let choose = move |level| {
        let old = body.outline.with_untracked(|s| s.title.clone());
        open.set(false);
        if body.apply_heading(level) && !old.is_empty() && level != 1 {
            let new = body.outline.get_untracked();
            if new.title.is_empty() {
                former_title.set(Some((new.generation, old)));
            }
        }
    };
    let highlight = move |level| {
        active.set(level);
        request_animation_frame(move || reveal_control(&format!("md-choice-{level}")));
    };
    let show = move || {
        let (level, first) = current.get_untracked();
        expanded.set(matches!(level, 5 | 6) || (!first && level == 1));
        open.set(true);
        highlight(if level > 6 { 0 } else { level });
    };
    let keys = move |ev: leptos::ev::KeyboardEvent| {
        if ev.is_composing() {
            return;
        }
        let key = ev.key();
        if !open.get_untracked() {
            if key == "ArrowDown" {
                ev.prevent_default();
                show();
            }
            return;
        }
        let first = current.get_untracked().1;
        let mut levels = vec![0];
        if first {
            levels.push(1);
        }
        levels.extend([2, 3, 4, 8]);
        if expanded.get_untracked() {
            if !first {
                levels.push(1);
            }
            levels.extend([5, 6]);
        }
        let index = levels
            .iter()
            .position(|n| *n == active.get_untracked())
            .unwrap_or(0);
        let n = levels.len();
        let next = match key.as_str() {
            "Escape" => {
                open.set(false);
                reveal_control("md-heading-tool");
                None
            }
            "Enter" | " " => {
                let level = levels[index];
                if level == 8 {
                    expanded.update(|v| *v = !*v);
                } else {
                    choose(level);
                }
                None
            }
            "Home" => Some(0),
            "End" => Some(n - 1),
            "ArrowDown" => Some((index + 1) % n),
            "ArrowUp" => Some((index + n - 1) % n),
            "Tab" => {
                open.set(false);
                return;
            }
            _ => return,
        };
        ev.prevent_default();
        ev.stop_propagation();
        if let Some(i) = next {
            highlight(levels[i]);
        }
    };
    let entry = move |level: u8| {
        let name = move || line_label(level, current.get().1).0;
        let checked = move || current.get().0 == level;
        view! {
            <Button variant=ButtonVariant::Text id=format!("md-choice-{level}") menu_item=true
                pressed=Signal::derive(checked)
                attr:data-active=move || (active.get()==level).then_some("true")
                on:mousemove=move |_| active.set(level)
                on:focusin=move |_| active.set(level)
                on_press=move |_| choose(level)>
                <span class="vk-md-heading-menu__item" data-heading-level=level.to_string()>
                    {name}
                    {(level == 1).then(|| view! {<small>{move || if current.get().1 {
                        "Dòng đầu bài, hiện ở danh sách và trang đọc"
                    } else { "Không đổi tên tác phẩm" }}</small>})}
                </span>
                <code aria-hidden="true">{"#".repeat(level.into())}</code>
                <span aria-hidden="true">{move || if checked() { "✓" } else { "" }}</span>
            </Button>
        }
    };
    view! {
        <div class="vk-md-heading-wrap relative" on:keydown=keys on:focusout=move |_| {
            #[cfg(feature="browser")]
            request_animation_frame(move || {
                if open.try_get_untracked() == Some(true) && !document().active_element()
                    .is_some_and(|el| el.closest(".vk-md-heading-wrap").ok().flatten().is_some()) {
                    open.set(false);
                }
            });
        }>
            <PlainTooltip prefer_above=true id="md-heading-tooltip" text=Signal::stored("Chọn kiểu dòng".to_owned())>
                <Button id="md-heading-tool" variant=ButtonVariant::Text
                    pressed=Signal::derive(move || body.is_heading())
                    expanded=Signal::derive(move || open.get()) has_popup="menu"
                    described_by="md-heading-tooltip"
                    accessible_label=Signal::derive(move || format!("Kiểu dòng, {}", label().0))
                    state=Signal::derive(move || blocked(body.state.get() != BodyState::Ready))
                    on_press=move |_| if open.get_untracked() {open.set(false)} else {show()}>
                    <span class="style-long">{move || label().0}</span>
                    <span class="style-short">{move || label().1}</span>
                    <Icon name=IconName::ExpandMore size=IconSize::Small />
                </Button>
            </PlainTooltip>
            <Show when=move || open.get()>
                <div id="md-heading-menu" class="vk-md-heading-menu" role="menu" aria-label="Chọn kiểu dòng">
                    {entry(0)}
                    <Show when=move || current.get().1>{entry(1)}</Show>
                    {entry(2)}{entry(3)}{entry(4)}
                    <Button variant=ButtonVariant::Text id="md-choice-8" menu_item=true
                        expanded=Signal::derive(move || expanded.get())
                        attr:data-active=move || (active.get()==8).then_some("true")
                        on:mousemove=move |_| active.set(8) on:focusin=move |_| active.set(8)
                        on_press=move |_| expanded.update(|v| *v = !*v)>"Cấp khác"<Icon name=IconName::ExpandMore /></Button>
                    <Show when=move || expanded.get()>
                        <Show when=move || !current.get().1>{entry(1)}</Show>
                        {entry(5)}{entry(6)}
                    </Show>
                </div>
            </Show>
            {move || previous_title(body,former_title).map(|name| view!{
                <div class="vk-title-loss" role="status">
                    {format!("“{name}” không còn là tên tác phẩm. Bài chưa có tên.")}
                    <Button variant=ButtonVariant::Text on_press=move |_| {
                        if let Some((generation,_)) = former_title.get_untracked() {
                            body.edit_outline(generation,"undo",0,"");
                            body.focus();
                        }
                    }>"Hoàn tác"</Button>
                </div>
            })}
        </div>
    }
}

#[derive(Clone, Copy)]
struct Controls {
    body: BodySource,
    on_jump: Callback<()>,
    form: RwSignal<Option<(u64, usize, &'static str)>>,
    menu: RwSignal<Option<usize>>,
    drag: RwSignal<Option<(u64, usize)>>,
    target: RwSignal<Option<(usize, bool)>>,
    message: RwSignal<&'static str>,
}

impl Controls {
    fn begin(self, generation: u64, from: usize, action: &'static str) {
        self.menu.set(None);
        self.message.set("");
        self.form.set(Some((generation, from, action)));
        request_animation_frame(|| {
            reveal_control("outline-name");
            #[cfg(feature = "browser")]
            {
                use wasm_bindgen::JsCast;
                if let Some(input) = document()
                    .get_element_by_id("outline-name")
                    .and_then(|el| el.dyn_into::<web_sys::HtmlInputElement>().ok())
                {
                    input.select();
                }
            }
        });
    }

    fn apply(self, generation: u64, from: usize, action: &str, value: &str) -> bool {
        self.menu.set(None);
        let changed = self.body.edit_outline(generation, action, from, value);
        self.message.set(if changed {
            ""
        } else {
            "Không thể đổi ở vị trí này. Hãy kiểm tra lại dàn ý."
        });
        changed
    }

    fn focus_row(self, fallback: usize) {
        let pos = self
            .body
            .outline
            .with_untracked(|s| s.active_from)
            .unwrap_or(fallback);
        request_animation_frame(move || reveal_control(&format!("outline-jump-{pos}")));
    }
}

#[component]
fn NameField(controls: Controls, current: String, hint: &'static str) -> impl IntoView {
    let initial = StoredValue::new(current.clone());
    let composition = StoredValue::new(false);
    let draft = RwSignal::new(current);
    let finish = move |value: String, again: bool| {
        let Some((generation, from, action)) = controls.form.try_get_untracked().flatten() else {
            return;
        };
        let changed = !value.trim().is_empty() && value.trim() != initial.get_value();
        controls.form.set(None);
        if changed && controls.apply(generation, from, action, &value) && again {
            if action == "append" {
                request_animation_frame(move || {
                    if controls.form.try_get_untracked() == Some(None)
                        && let Some(generation) =
                            controls.body.outline.try_with_untracked(|s| s.generation)
                    {
                        controls.begin(generation, 0, "append");
                    }
                });
            } else {
                controls.focus_row(from);
            }
        }
    };
    view! {
        <div
            on:compositionstart=move |_|composition.set_value(true)
            on:compositionend=move |_|composition.set_value(false)
            // Closing the form can dispose its owner before the browser dispatches blur.
            on:focusout=move |ev| if composition.try_get_value()==Some(false){finish(event_target_value(&ev),false)}
            on:keydown=move |ev| {
                if ev.is_composing() || composition.get_value() {return;}
                match ev.key().as_str() {
                    "Enter" => {
                        ev.stop_propagation(); ev.prevent_default();
                        finish(event_target_value(&ev),true);
                    }
                    "Escape" => {
                        ev.stop_propagation(); ev.prevent_default();
                        let form = controls.form.get_untracked();
                        controls.form.set(None);
                        if let Some((_,from,action))=form {
                            let id=match action {
                                "append" => "outline-append".to_owned(),
                                "title" => "outline-title".to_owned(),
                                _=>format!("outline-jump-{from}")
                            };
                            request_animation_frame(move || reveal_control(&id));
                        }
                    }
                    _=>()
                }
            }>
            <vink_ui::TextField id="outline-name" label=hint value=Signal::derive(move || draft.get())
                variant=vink_ui::FieldVariant::FloatingTonal
                on_input=move |edit:vink_ui::TextInput| draft.set(edit.value) />
        </div>
    }
}

#[component]
pub(super) fn OutlinePanel(
    body: BodySource,
    on_jump: Callback<()>,
    former_title: FormerTitle,
) -> impl IntoView {
    let c = Controls {
        body,
        on_jump,
        form: RwSignal::new(None),
        menu: RwSignal::new(None),
        drag: RwSignal::new(None),
        target: RwSignal::new(None),
        message: RwSignal::new(""),
    };
    // Do not remount the tree or an IME field for a caret change.
    let tree = Memo::new(move |_| {
        body.outline
            .with(|s| (s.generation, s.items.clone(), s.status))
    });
    let generation = move || body.outline.with_untracked(|s| s.generation);
    let empty_title = move || body.outline.with(|s| s.title.is_empty());
    let adding = move || c.form.get().is_some_and(|(_, _, a)| a == "append");
    view! {
        <nav class="vk-editor-outline__nav" aria-label="Mục lục bài viết"
            on:keydown=move |ev| if ev.key()=="Escape" && let Some(from)=c.menu.get_untracked() {
                ev.stop_propagation(); ev.prevent_default(); c.menu.set(None);
                request_animation_frame(move || reveal_control(&format!("outline-more-{from}")));
            }>
            <div class="vk-editor-outline__scroll">
            <Show when=empty_title>
                <div class="outline-title">
                    <small>"Bài chưa có tên"</small>
                    <Show when=move || c.form.get().is_some_and(|(_,_,a)|a=="title") fallback=move || view!{
                        <Button variant=ButtonVariant::Text id="outline-title" on_press=move |_| c.begin(generation(),0,"title")>"Đặt tên tác phẩm"</Button>
                        {move || previous_title(body,former_title).map(|name| view!{
                            <Button variant=ButtonVariant::Text on_press=move |_| {
                                if let Some((g,_))=former_title.get_untracked() {c.apply(g,0,"undo","");}
                            }>{format!("Dùng lại “{name}” làm tên")}</Button>
                        })}
                    }>
                        <NameField controls=c current=String::new() hint="Tên tác phẩm" />
                    </Show>
                </div>
            </Show>
            {move || {
                let (g,items,status)=tree.get();
                if body.state.get()==BodyState::Failed {
                    return view!{<p class="vk-editor-outline__empty">"Không mở được mục lục. Hãy tải lại trang."</p>}.into_any();
                }
                let mut rows=items.into_iter().peekable();
                let title=rows.next_if(|i|i.is_title).map(|item|row(c,g,item,None));
                let list=level_view(c,g,&mut rows,0);
                let content = if let Some(title) = title {
                    // Keep the manuscript hierarchy for assistive technology even though
                    // the title has a distinct visual treatment and cannot be moved.
                    view!{<ul class="vk-editor-outline__list" role="list"><li>{title}{list}</li></ul>}.into_any()
                } else {
                    list
                };
                view!{
                    {content}
                    {(status==OutlineStatus::Partial).then(||view!{<p class="vk-editor-outline__empty">"Đang cập nhật phần còn lại…"</p>})}
                }.into_any()
            }}
            </div>
            // Always in reach, however long the outline is (#1435).
            <div class="vk-editor-outline__footer">
                <Show when=adding fallback=move || view!{
                    <Button variant=ButtonVariant::Text id="outline-append" leading=IconName::Add
                        on_press=move |_| c.begin(generation(),0,"append")>"Thêm chương"</Button>
                }>
                    <div class="vk-editor-outline__naming">
                        <NameField controls=c current=String::new() hint="Tên chương" />
                        <small>"Enter để thêm tiếp, Esc để dừng"</small>
                    </div>
                </Show>
                <p class="outline-total"><span class="vk-ui-visually-hidden">"Cả bài "</span>{move || body.outline.with(|s| format!("{} từ",s.words))}</p>
                <span role="status">{move || c.message.get()}</span>
            </div>
        </nav>
    }
}

fn level_view(
    c: Controls,
    generation: u64,
    rows: &mut std::iter::Peekable<std::vec::IntoIter<OutlineItem>>,
    parent: u8,
) -> AnyView {
    let mut content = Vec::new();
    while let Some(item) = rows.next_if(|i| i.level > parent) {
        let nested = rows
            .peek()
            .is_some_and(|next| next.level > item.level)
            .then(|| level_view(c, generation, rows, item.level));
        content.push(view! {<li>{row(c,generation,item,nested)}</li>});
    }
    view! {<ul class="vk-editor-outline__list" role="list">{content}</ul>}.into_any()
}

fn row(c: Controls, generation: u64, item: OutlineItem, children: Option<AnyView>) -> AnyView {
    let OutlineItem {
        level,
        from,
        title,
        is_title,
        root,
        words,
    } = item;
    let (tier, indent) = outline_item_tier(level, is_title);
    let has_children = children.is_some();
    let folded = RwSignal::new(false);
    let name = StoredValue::new(title.clone());
    let text = if title.is_empty() {
        "Chưa đặt tên".to_owned()
    } else {
        title
    };
    let more = format!(
        "{} {text}",
        if is_title {
            "Đổi tên"
        } else {
            "Tùy chọn"
        }
    );
    let editable = root && !is_title;
    let menu = move || c.menu.get() == Some(from);
    let move_row = move |action| {
        if c.apply(generation, from, action, "") {
            c.focus_row(from);
        }
    };
    let input = move || {
        c.form
            .get()
            .filter(|(_, pos, a)| *pos == from && matches!(*a, "rename" | "child" | "sibling"))
    };
    let drag = move |ev: leptos::ev::DragEvent| {
        if !editable || c.drag.get_untracked().is_none() {
            return;
        }
        ev.prevent_default();
        #[cfg(feature = "browser")]
        {
            use wasm_bindgen::JsCast;
            if let Some(transfer) = ev.data_transfer() {
                transfer.set_drop_effect("move");
            }
            if let Some(target) = ev
                .current_target()
                .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            {
                let rect = target.get_bounding_client_rect();
                c.target.set(Some((
                    from,
                    f64::from(ev.client_y()) > rect.top() + rect.height() / 2.0,
                )));
            }
        }
    };
    let mouse = StoredValue::new(false);
    view!{
        <div class="vk-editor-outline__entry" class:outline-title=is_title style=format!("--outline-indent:{indent}")>
            <div class="outline-row" draggable=editable.to_string()
                class=("before",move || c.target.get()==Some((from,false)))
                class=("after",move || c.target.get()==Some((from,true)))
                on:pointerdown=move |ev|mouse.set_value(ev.pointer_type()=="mouse")
                on:dragstart=move |ev| {
                    if !editable || !mouse.get_value(){ev.prevent_default();return;}
                    // Negotiate a move even on platforms which require a payload.
                    // The chapter and its source positions stay inside this editor.
                    #[cfg(feature="browser")]
                    if let Some(transfer) = ev.data_transfer() {
                        transfer.set_effect_allowed("move");
                        let _ = transfer.set_data("application/x-vink-outline", "move");
                    }
                    c.target.set(None);
                    c.drag.set(Some((generation,from)));c.menu.set(None);
                }
                on:dragover=drag
                on:dragend=move |_| {c.drag.set(None); c.target.set(None);}
                on:drop=move |ev| {
                    ev.prevent_default();
                    let source=c.drag.get_untracked();
                    let target=c.target.get_untracked();
                    c.drag.set(None);c.target.set(None);
                    if let (Some((g,pos)),Some((dest,after)))=(source,target) && dest==from
                        && c.apply(g,pos,if after {"after"} else {"before"},&from.to_string()) {
                        c.focus_row(pos);
                    }
                }
                on:keydown=move |ev| {
                    if ev.is_composing() || !root{return;}
                    match ev.key().as_str(){
                        "F2"=>c.begin(generation,from,"rename"),
                        "ArrowUp" if editable && ev.alt_key()=>move_row("up"),
                        "ArrowDown" if editable && ev.alt_key()=>move_row("down"),
                        _=>return
                    }
                    ev.prevent_default();ev.stop_propagation();
                }>
                {has_children.then(||view!{
                    <span class="outline-fold">
                        <Button variant=ButtonVariant::Text expanded=Signal::derive(move || !folded.get())
                            accessible_label=Signal::stored(format!("Thu hoặc mở {text}"))
                            on_press=move |_| folded.update(|f| *f = !*f)>
                            <Icon name=IconName::ExpandMore size=IconSize::Small />
                        </Button>
                    </span>
                })}
                <Button variant=ButtonVariant::Text id=format!("outline-jump-{from}")
                    attr:aria-current=move || c.body.outline.with(|s|(s.active_from==Some(from)).then_some("location"))
                    on_press=move |_| {
                        c.menu.set(None);
                        if c.body.jump_to_heading(from,generation){c.on_jump.run(());}
                    }>
                    // The first row looks like a name; say so for a reader who cannot see that.
                    {is_title.then(|| view!{<span class="vk-ui-visually-hidden">"Tên tác phẩm: "</span>})}
                    <span class=tier data-heading-level=level.to_string() data-heading-from=from.to_string()>{text.clone()}</span>
                </Button>
                {(level==2 && root).then(||view!{<small class="outline-count" aria-label=format!("{words} từ")>{words}</small>})}
                {root.then(||view!{
                    <span class="outline-more">
                        {if is_title {
                            view! { <Button variant=ButtonVariant::Text id=format!("outline-more-{from}")
                                accessible_label=Signal::stored(more)
                                on_press=move |_| c.begin(generation,from,"rename")><Icon name=IconName::Edit size=IconSize::Small /></Button> }
                        } else {
                            view! { <Button variant=ButtonVariant::Text id=format!("outline-more-{from}")
                                accessible_label=Signal::stored(more) expanded=Signal::derive(menu)
                                on_press=move |_| c.menu.update(|m|*m=(*m!=Some(from)).then_some(from))><Icon name=IconName::MoreHoriz size=IconSize::Small /></Button> }
                        }}
                    </span>
                })}
            </div>
            <Show when=menu>
                <div class="outline-actions" role="group" aria-label="Thao tác đề mục">
                    <Button variant=ButtonVariant::Text on_press=move |_| c.begin(generation,from,"rename")>"Đổi tên"<kbd>"F2"</kbd></Button>
                    {(level<6).then(||view!{<Button variant=ButtonVariant::Text on_press=move |_| c.begin(generation,from,"child")>"Thêm mục con"</Button>})}
                    <Button variant=ButtonVariant::Text on_press=move |_| c.begin(generation,from,"sibling")>"Thêm ngay sau mục này"</Button>
                    <Button variant=ButtonVariant::Text on_press=move |_| move_row("up")>"Chuyển lên"<kbd>"Alt+↑"</kbd></Button>
                    <Button variant=ButtonVariant::Text on_press=move |_| move_row("down")>"Chuyển xuống"<kbd>"Alt+↓"</kbd></Button>
                </div>
            </Show>
            {move ||input().map(|(_,_,a)|view!{
                <NameField controls=c current=if a=="rename"{name.get_value()}else{String::new()} hint="Tên đề mục" />
            })}
            {children.map(|list|view!{<div hidden=move || folded.get()>{list}</div>})}
        </div>
    }.into_any()
}

fn outline_item_tier(level: u8, is_first_h1: bool) -> (&'static str, u8) {
    if is_first_h1 {
        ("vk-editor-outline__item vk-editor-outline__item--title", 0)
    } else {
        match level {
            1 | 2 => ("vk-editor-outline__item vk-editor-outline__item--h2", 0),
            3 => ("vk-editor-outline__item vk-editor-outline__item--sub", 1),
            4 => ("vk-editor-outline__item vk-editor-outline__item--sub", 2),
            _ => ("vk-editor-outline__item vk-editor-outline__item--sub", 3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outline_item_tier_assigns_title_to_first_h1_and_caps_subheadings() {
        assert_eq!(
            outline_item_tier(1, true),
            ("vk-editor-outline__item vk-editor-outline__item--title", 0)
        );
        assert_eq!(
            outline_item_tier(2, false),
            ("vk-editor-outline__item vk-editor-outline__item--h2", 0)
        );
        assert_eq!(
            outline_item_tier(3, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 1)
        );
        assert_eq!(
            outline_item_tier(4, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 2)
        );
        assert_eq!(
            outline_item_tier(5, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 3)
        );
        assert_eq!(
            outline_item_tier(6, false),
            ("vk-editor-outline__item vk-editor-outline__item--sub", 3)
        );
    }
}
