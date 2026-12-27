//! The one readout of a draft's save state (`#save-slot`, #217, #593, #1366). The editor owns the
//! save authority and projects it into [`SaveSlotState`]; the slot only shows it.

use leptos::prelude::*;
use vink_ui::{Icon, IconName, IconSize};

/// What the server is known to hold. A problem exists only inside [`SaveSlotState::Failed`], so
/// “saved, but failed” cannot be written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveSlotState {
    /// A page the author has not written on and the server has never seen.
    New,
    Loading,
    Unsaved,
    Saving,
    Saved,
    Conflict,
    Failed(SaveSlotProblem),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SaveSlotProblem {
    /// The write may have landed; never shown as saved or as refused.
    Uncertain,
    /// The write did not land.
    Rejected,
    /// The server refused the chosen tags.
    Refused,
    /// The words are safe; a part beside them could not be read.
    Partial,
}

impl SaveSlotState {
    /// `data-status`: the editor's CSS and browser checks read these words.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Loading => "loading",
            Self::Unsaved => "unsaved",
            Self::Saving => "saving",
            Self::Saved => "saved",
            Self::Conflict => "conflict",
            Self::Failed(_) => "failed",
        }
    }

    /// `data-problem`, absent while nothing is wrong.
    pub const fn problem(self) -> Option<&'static str> {
        match self {
            Self::Conflict => Some("conflict"),
            Self::Failed(problem) => Some(match problem {
                SaveSlotProblem::Uncertain => "uncertain",
                SaveSlotProblem::Rejected => "rejected",
                SaveSlotProblem::Refused => "refused",
                SaveSlotProblem::Partial => "partial",
            }),
            _ => None,
        }
    }

    /// Success has no icon of its own; only failures and conflicts carry one.
    const fn icon(self) -> Option<IconName> {
        match self {
            Self::Conflict | Self::Failed(SaveSlotProblem::Uncertain) => Some(IconName::Warning),
            Self::Failed(_) => Some(IconName::Error),
            _ => None,
        }
    }
}

/// Saving is quiet: an empty `status` shows no text, icon or announcement, while the live region
/// stays mounted for the next problem and `state` keeps the truth.
#[component]
pub fn SaveSlot(
    #[prop(into)] state: Signal<SaveSlotState>,
    #[prop(into)] status: Signal<String>,
    /// The save button already reads “Đã lưu”; say it here for assistive technology only.
    #[prop(optional, into)]
    confirms_saved: Signal<bool>,
) -> impl IntoView {
    let status_attr = move || state.get().as_str();
    let problem = move || state.get().problem();
    let quiet = move || status.with(String::is_empty).then_some("true");
    view! {
        <div
            id="save-slot"
            class="vk-save-slot"
            data-status=status_attr
            data-problem=problem
            data-quiet=quiet
        >
            <span class="vk-save-slot__readout inline-flex items-center gap-vk-2 min-w-0">
                {move || state.get().icon().filter(|_| quiet().is_none()).map(|name| view! {
                    <span class="vk-save-slot__icon inline-flex flex-none items-center" aria-hidden="true">
                        <Icon name size=IconSize::Small />
                    </span>
                })}
                <p
                    class="vk-save-status"
                    class:vk-ui-visually-hidden=move || confirms_saved.get()
                    role="status"
                    aria-live="polite"
                    aria-atomic="true"
                    data-testid="save-status"
                    data-status=status_attr
                    data-problem=problem
                    data-quiet=quiet
                >
                    {move || if confirms_saved.get() { "Đã lưu".to_owned() } else { status.get() }}
                </p>
            </span>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn render(state: SaveSlotState, status: &'static str) -> String {
        Owner::new().with(|| view! { <SaveSlot state status /> }.to_html())
    }

    #[test]
    fn every_state_keeps_the_words_css_and_browser_checks_read() {
        use SaveSlotProblem::{Partial, Refused, Rejected, Uncertain};
        use SaveSlotState::{Conflict, Failed, Loading, New, Saved, Saving, Unsaved};
        for (state, status, problem, icon) in [
            (New, "new", None, None),
            (Loading, "loading", None, None),
            (Unsaved, "unsaved", None, None),
            (Saving, "saving", None, None),
            (Saved, "saved", None, None),
            (Conflict, "conflict", Some("conflict"), Some("warning")),
            (
                Failed(Uncertain),
                "failed",
                Some("uncertain"),
                Some("warning"),
            ),
            (Failed(Rejected), "failed", Some("rejected"), Some("error")),
            (Failed(Refused), "failed", Some("refused"), Some("error")),
            (Failed(Partial), "failed", Some("partial"), Some("error")),
        ] {
            let html = render(state, "Trạng thái");
            assert_eq!(
                html.matches(&format!("data-status=\"{status}\"")).count(),
                2,
                "{html}"
            );
            assert_eq!(
                html.matches("data-problem=").count(),
                if problem.is_some() { 2 } else { 0 },
                "{html}"
            );
            if let Some(problem) = problem {
                assert!(
                    html.contains(&format!("data-problem=\"{problem}\"")),
                    "{html}"
                );
            }
            assert_eq!(
                html.contains("vk-save-slot__icon"),
                icon.is_some(),
                "{html}"
            );
            if let Some(icon) = icon {
                assert!(html.contains(&format!("data-icon=\"{icon}\"")), "{html}");
            }
            assert!(!html.contains("data-quiet"), "{html}");
        }
    }

    #[test]
    fn a_clean_save_is_silent_but_keeps_the_live_region_and_truthful_state() {
        let html = render(SaveSlotState::Saved, "");
        assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
        assert_eq!(html.matches("aria-live=\"polite\"").count(), 1, "{html}");
        assert!(html.contains("data-status=\"saved\""), "{html}");
        assert_eq!(html.matches("data-quiet=\"true\"").count(), 2, "{html}");
        assert!(
            !html.contains("Đã lưu") && !html.contains("vk-save-slot__icon"),
            "{html}"
        );
        let quiet_failure = render(SaveSlotState::Failed(SaveSlotProblem::Rejected), "");
        assert!(
            !quiet_failure.contains("vk-save-slot__icon"),
            "{quiet_failure}"
        );
    }

    #[test]
    fn a_confirmed_press_is_spoken_without_a_second_visible_readout() {
        let html = Owner::new().with(|| {
            view! { <SaveSlot state=SaveSlotState::Saved status="" confirms_saved=true /> }
                .to_html()
        });
        assert!(
            html.contains("Đã lưu") && html.contains("vk-ui-visually-hidden"),
            "{html}"
        );
    }
}
