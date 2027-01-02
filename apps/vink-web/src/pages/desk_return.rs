//! The way back to Bàn viết. The editor, a submission, a deletion and a review all return there, so
//! none of them needs to know the page itself.

use leptos::prelude::*;

#[derive(Clone, Copy)]
struct LastDesk {
    tab: RwSignal<crate::author_works::DeskTab>,
    place: StoredValue<Option<DeskPlace>>,
}

/// How the author left the list (#1153 AC-06): the “Đã đăng” tools and the row they opened.
/// It belongs to one confirmed scope, so another account never sees the name that was typed.
#[derive(Clone, Default)]
pub(super) struct DeskPlace {
    pub scope: String,
    pub name: String,
    pub status: crate::author_works::StatusFilter,
    pub sort: crate::draft_list::DraftSort,
    pub opened: Option<OpenedRow>,
}

/// The row a link was followed from, by its position on screen rather than a scroll offset:
/// the list may have changed by the time the author returns.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OpenedRow {
    pub tab: crate::author_works::DeskTab,
    pub id: String,
    pub top: f64,
    pub pages: usize,
}

/// The Bàn viết tab this page last showed (VDR-DESK-TABS@r1) and the author's place in its list.
/// Leaving the editor, a submission, a deletion or a review return there. Nothing is stored: a
/// reload opens the default tab, unfiltered.
#[derive(Clone, Copy)]
pub(crate) struct DeskReturn(Option<LastDesk>);

impl DeskReturn {
    pub(crate) fn provide() {
        provide_context(LastDesk {
            tab: RwSignal::new(crate::author_works::DeskTab::Published),
            place: StoredValue::new(None),
        });
    }

    /// Read while a component is set up: event handlers run outside the owner of the context.
    pub(crate) fn current() -> Self {
        Self(use_context::<LastDesk>())
    }

    pub(crate) fn remember(self, tab: crate::author_works::DeskTab) {
        if let Some(last) = self.0 {
            last.tab.try_set(tab);
        }
    }

    /// The place `scope` left, once per return: a later visit does not jump to an old row.
    pub(super) fn take_place(self, scope: &str) -> DeskPlace {
        self.0
            .and_then(|last| last.place.try_update_value(Option::take).flatten())
            .filter(|place| place.scope == scope)
            .unwrap_or_default()
    }

    #[cfg(any(feature = "browser", test))]
    pub(super) fn keep_place(self, place: DeskPlace) {
        if let Some(last) = self.0 {
            last.place.try_set_value(Some(place));
        }
    }

    #[cfg(any(feature = "browser", test))]
    pub(super) fn keep_opened(self, row: OpenedRow) {
        if let Some(last) = self.0 {
            last.place.try_update_value(|place| {
                if let Some(place) = place {
                    place.opened = Some(row);
                }
            });
        }
    }

    /// `/desk` or `/desk?tab=drafts`.
    pub(crate) fn href(self) -> String {
        crate::routes::desk_tab_href(
            self.0
                .and_then(|last| last.tab.try_get_untracked())
                .unwrap_or(crate::author_works::DeskTab::Published),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_way_back_to_the_desk_opens_the_last_tab_and_defaults_to_published() {
        use crate::author_works::DeskTab;
        let owner = Owner::new();
        owner.with(|| {
            assert_eq!(
                DeskReturn::current().href(),
                "/desk",
                "no context: the default tab"
            );
            DeskReturn::provide();
            let back = DeskReturn::current();
            assert_eq!(back.href(), "/desk");
            back.remember(DeskTab::Drafts);
            assert_eq!(DeskReturn::current().href(), "/desk?tab=drafts");
            back.remember(DeskTab::Published);
            assert_eq!(back.href(), "/desk");
        });
    }

    #[test]
    fn a_place_in_the_desk_list_returns_once_and_only_to_the_scope_that_left_it() {
        use crate::{
            author_works::{DeskTab, StatusFilter},
            draft_list::DraftSort,
        };
        let owner = Owner::new();
        owner.with(|| {
            DeskReturn::provide();
            let desk = DeskReturn::current();
            let place = DeskPlace {
                scope: "a".into(),
                name: "mưa".into(),
                status: StatusFilter::OPTIONS[1],
                sort: DraftSort::Title,
                opened: None,
            };
            let row = OpenedRow {
                tab: DeskTab::Published,
                id: "draft-row-1".into(),
                top: 120.0,
                pages: 2,
            };
            desk.keep_place(place.clone());
            desk.keep_opened(row.clone());
            let back = DeskReturn::current().take_place("a");
            assert_eq!(back.name, "mưa");
            assert_eq!(back.status, StatusFilter::OPTIONS[1]);
            assert_eq!(back.sort, DraftSort::Title);
            assert_eq!(back.opened, Some(row));
            assert!(desk.take_place("a").opened.is_none(), "used once");

            desk.keep_place(place);
            let other = desk.take_place("b");
            assert!(other.name.is_empty() && other.status == StatusFilter::ALL);
            assert!(
                desk.take_place("a").name.is_empty(),
                "dropped, not kept for later"
            );
        });
    }
}
