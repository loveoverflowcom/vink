//! Choosing the person whose actions the audit shows (#1353): type a name, an `@địa chỉ` or
//! paste a whole member ID, then pick one row. The filter sends only that person's ID.
//!
//! CHOICE-01 A: Nhật ký is the only caller in Vink Admin, so this stays here and not in the UI
//! System. [`Search`] owns the order of events; the component owns the timer and the DOM.

use std::time::Duration;

use leptos::ev::KeyboardEvent;
use leptos::prelude::*;
use vink_ui::{
    Avatar, AvatarKind, AvatarSize, FieldVariant, IconButton, IconName, TextField, TextInput,
};

use super::state::is_uuid;
use crate::api::{self, Failure, PersonRef};
use crate::identity::avatar_image;
use crate::session::AdminSession;

const DEBOUNCE: Duration = Duration::from_millis(300);
const MIN_CHARS: usize = 2;
const LIMIT: u8 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Lookup {
    Text(String),
    Id(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Idle,
    Waiting,
    Found(Vec<PersonRef>),
    Failed,
}

/// One text at a time: every edit supersedes the lookup of the previous one.
#[derive(Clone, Debug, Default)]
struct Search {
    seq: u64,
    phase: Phase,
    active: Option<usize>,
}

impl Search {
    /// The lookup to start after the pause, if this text asks for one. Text that an input method
    /// is still composing asks for nothing and drops what an earlier text would have shown.
    fn typed(&mut self, input: &TextInput) -> Option<(u64, Lookup)> {
        self.seq += 1;
        self.phase = Phase::Idle;
        self.active = None;
        let text = input.value.trim();
        if input.composing || text.trim_start_matches('@').chars().count() < MIN_CHARS {
            return None;
        }
        self.phase = Phase::Waiting;
        Some((
            self.seq,
            if is_uuid(text) {
                Lookup::Id(text.to_ascii_lowercase())
            } else {
                Lookup::Text(text.to_owned())
            },
        ))
    }

    fn current(&self, seq: u64) -> bool {
        self.seq == seq && self.phase == Phase::Waiting
    }

    /// A late answer to an older text changes nothing.
    fn answered(&mut self, seq: u64, reply: Result<Vec<PersonRef>, Failure>) {
        if self.current(seq) {
            self.phase = reply.map_or(Phase::Failed, Phase::Found);
        }
    }

    fn close(&mut self) {
        self.seq += 1;
        self.phase = Phase::Idle;
        self.active = None;
    }

    fn people(&self) -> &[PersonRef] {
        match &self.phase {
            Phase::Found(people) => people,
            _ => &[],
        }
    }

    fn step(&mut self, forward: bool) {
        let count = self.people().len();
        if count == 0 {
            return;
        }
        self.active = Some(match (self.active, forward) {
            (None, true) => 0,
            (None, false) => count - 1,
            (Some(at), true) => (at + 1) % count,
            (Some(at), false) => (at + count - 1) % count,
        });
    }

    fn chosen(&self) -> Option<&PersonRef> {
        self.people().get(self.active?)
    }

    fn status(&self) -> String {
        match &self.phase {
            Phase::Found(people) if people.is_empty() => "Không tìm thấy thành viên.".into(),
            Phase::Found(people) => format!("{} thành viên", people.len()),
            Phase::Failed => "Chưa tìm được thành viên.".into(),
            Phase::Idle | Phase::Waiting => String::new(),
        }
    }
}

async fn look_up(lookup: Lookup) -> Result<Vec<PersonRef>, Failure> {
    match lookup {
        Lookup::Text(text) => api::list_members(&text, None, Some(LIMIT))
            .await
            .map(|page| page.items.into_iter().map(PersonRef::from).collect()),
        Lookup::Id(id) => api::find_member_by_id(&id)
            .await
            .map(|member| member.map(PersonRef::from).into_iter().collect()),
    }
}

/// `id` names the text input, `{id}-options` the list and `{id}-clear` the button that drops
/// the chosen person.
#[component]
pub fn PeoplePicker(
    id: &'static str,
    label: &'static str,
    #[prop(into)] text: Signal<String>,
    #[prop(into)] person: Signal<Option<PersonRef>>,
    #[prop(into)] error: Signal<Option<String>>,
    on_text: Callback<String>,
    on_pick: Callback<Option<PersonRef>>,
) -> impl IntoView {
    let session = AdminSession::get();
    let search = RwSignal::new(Search::default());
    let timer = StoredValue::new(None::<TimeoutHandle>);
    let stop_timer = move || {
        if let Some(handle) = timer.try_update_value(Option::take).flatten() {
            handle.clear();
        }
    };
    on_cleanup(stop_timer);

    let run = move |seq: u64, lookup: Lookup| {
        let Some(scope) = session.scope() else { return };
        leptos::task::spawn_local(async move {
            let reply = look_up(lookup).await;
            if search.is_disposed() || session.scope().as_ref() != Some(&scope) {
                return;
            }
            if let Err(failure) = &reply
                && failure.ends_session()
            {
                session.refused(failure);
                return;
            }
            search.update(|s| s.answered(seq, reply));
        });
    };
    let typed = move |input: TextInput| {
        stop_timer();
        on_text.run(input.value.clone());
        let next = search.try_update(|s| s.typed(&input)).flatten();
        if let Some((seq, lookup)) = next {
            let handle = set_timeout_with_handle(move || run(seq, lookup), DEBOUNCE).ok();
            timer.set_value(handle);
        }
    };
    let pick = move |chosen: PersonRef| {
        stop_timer();
        search.update(Search::close);
        on_pick.run(Some(chosen));
        crate::focus_target(format!("{id}-clear"));
    };
    let open = Memo::new(move |_| search.with(|s| !s.people().is_empty()));
    let on_key = move |ev: KeyboardEvent| {
        // 229 is a key the input method took; its Enter only ends the composition.
        if ev.is_composing() || ev.key_code() == 229 || !open.get_untracked() {
            return;
        }
        match ev.key().as_str() {
            key @ ("ArrowDown" | "ArrowUp") => {
                ev.prevent_default();
                search.update(|s| s.step(key == "ArrowDown"));
            }
            "Enter" => {
                if let Some(chosen) = search.with_untracked(|s| s.chosen().cloned()) {
                    ev.prevent_default();
                    pick(chosen);
                }
            }
            "Escape" => {
                ev.prevent_default();
                ev.stop_propagation();
                search.update(Search::close);
            }
            _ => {}
        }
    };

    let input = NodeRef::<leptos::html::Input>::new();
    Effect::new(move |_| {
        let Some(input) = input.get() else { return };
        let active = search.with(|s| s.active.filter(|_| !s.people().is_empty()));
        let _ = input.set_attribute("role", "combobox");
        let _ = input.set_attribute("aria-autocomplete", "list");
        let _ = input.set_attribute("aria-controls", &format!("{id}-options"));
        let _ = input.set_attribute("aria-expanded", if open.get() { "true" } else { "false" });
        let _ = match active {
            Some(at) => input.set_attribute("aria-activedescendant", &format!("{id}-option-{at}")),
            None => input.remove_attribute("aria-activedescendant"),
        };
    });

    let field = move || {
        view! {
            <div class="vk-admin-picker" on:keydown=on_key
                on:focusout=move |_| {
                    stop_timer();
                    search.update(Search::close);
                }>
                <TextField id label variant=FieldVariant::Underline placeholder="Tên hoặc @địa chỉ"
                    autocomplete="off" input_ref=input value=text error on_input=typed />
                <ul id=format!("{id}-options") class="vk-admin-picker__options" role="listbox"
                    aria-label=label hidden=move || !open.get()>
                    {move || search.with(|s| {
                        let active = s.active;
                        s.people().iter().cloned().enumerate().map(|(at, person)| {
                            let chosen = person.clone();
                            let principal_id = person.principal_id.clone();
                            view! {
                                <li id=format!("{id}-option-{at}") class="vk-admin-picker__option" role="option"
                                    data-person=principal_id
                                    aria-selected=if active == Some(at) { "true" } else { "false" }
                                    // Keeps focus in the field, so the list is still open at the click.
                                    on:mousedown=|ev| ev.prevent_default()
                                    on:click=move |_| pick(chosen.clone())>
                                    <PersonLine person />
                                </li>
                            }
                        }).collect_view()
                    })}
                </ul>
                <p id=format!("{id}-status") class="vk-admin-summary" role="status" aria-live="polite"
                    class=("vk-ui-visually-hidden", move || open.get())>
                    {move || search.with(Search::status)}
                </p>
            </div>
        }
    };

    move || match person.get() {
        Some(person) => {
            let remove = format!("Bỏ chọn {}", person.display_name);
            let principal_id = person.principal_id.clone();
            view! {
                <div class="vk-admin-picker" role="group" aria-labelledby=format!("{id}-label")>
                    <span id=format!("{id}-label") class="vk-admin-picker__label">{label}</span>
                    <div class="vk-admin-picker__chosen" id=format!("{id}-chosen")
                        data-person=principal_id>
                        <PersonLine person />
                        <IconButton id=format!("{id}-clear") icon=IconName::Close label=remove
                            on_press=move |_| {
                                on_pick.run(None);
                                crate::focus_target(id);
                            } />
                    </div>
                </div>
            }
            .into_any()
        }
        None => field().into_any(),
    }
}

#[component]
fn PersonLine(person: PersonRef) -> impl IntoView {
    view! {
        <span class="vk-admin-person">
            <Avatar
                name=person.display_name.clone()
                identity_key=person.principal_id
                image=Signal::stored(avatar_image(person.avatar.as_ref()))
                size=AvatarSize::Small
                kind=AvatarKind::Account
                decorative=true
            />
            <span class="vk-admin-person__text">
                <span class="vk-admin-person__name">{person.display_name}</span>
                {person.handle.map(|handle| view! {
                    <span class="vk-admin-person__handle">{format!("@{handle}")}</span>
                })}
            </span>
        </span>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str) -> PersonRef {
        PersonRef {
            principal_id: id.into(),
            display_name: format!("Thành viên {id}"),
            handle: None,
            avatar: None,
            standing: "active".into(),
        }
    }

    fn text(value: &str) -> TextInput {
        TextInput {
            value: value.into(),
            composing: false,
        }
    }

    #[test]
    fn two_characters_ask_and_a_composition_never_does() {
        let mut search = Search::default();
        for short in ["", " b ", "@", "@b"] {
            assert_eq!(search.typed(&text(short)), None, "{short:?}");
        }
        let composing = TextInput {
            value: "bùi".into(),
            composing: true,
        };
        assert_eq!(search.typed(&composing), None);
        assert!(matches!(
            search.typed(&text(" @bu ")),
            Some((_, Lookup::Text(q))) if q == "@bu"
        ));
        assert!(matches!(
            search.typed(&text("44444444-4444-4444-8444-44444444444A")),
            Some((_, Lookup::Id(id))) if id.ends_with("4a")
        ));
    }

    #[test]
    fn a_late_answer_never_replaces_a_newer_text() {
        let mut search = Search::default();
        let (first, _) = search.typed(&text("bù")).unwrap();
        let (second, _) = search.typed(&text("bùi")).unwrap();
        search.answered(second, Ok(vec![person("moi")]));
        search.answered(first, Ok(vec![person("cu")]));
        assert_eq!(search.people()[0].principal_id, "moi");
        // Composing again hides the list, and the answer already on its way stays out.
        let (third, _) = search.typed(&text("bùi đ")).unwrap();
        search.typed(&TextInput {
            value: "bùi đă".into(),
            composing: true,
        });
        search.answered(third, Ok(vec![person("tre")]));
        assert!(search.people().is_empty());
    }

    #[test]
    fn arrows_go_around_and_only_a_marked_person_is_chosen() {
        let mut search = Search::default();
        search.step(true);
        assert_eq!(search.chosen(), None);
        let (seq, _) = search.typed(&text("thành")).unwrap();
        search.answered(seq, Ok(vec![person("a"), person("b")]));
        assert_eq!(search.chosen(), None, "nothing is chosen for the person");
        search.step(false);
        assert_eq!(search.chosen().unwrap().principal_id, "b");
        search.step(true);
        assert_eq!(search.chosen().unwrap().principal_id, "a");
        search.close();
        assert_eq!(search.chosen(), None);
    }

    #[test]
    fn nobody_found_and_a_failed_lookup_read_differently() {
        let mut search = Search::default();
        let (seq, _) = search.typed(&text("zz")).unwrap();
        search.answered(seq, Ok(Vec::new()));
        assert_eq!(search.status(), "Không tìm thấy thành viên.");
        let (seq, _) = search.typed(&text("zzz")).unwrap();
        search.answered(seq, Err(Failure::Network));
        assert_eq!(search.status(), "Chưa tìm được thành viên.");
    }
}
