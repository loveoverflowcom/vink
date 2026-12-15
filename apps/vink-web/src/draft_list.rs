//! Presentation rules for private drafts and draft creation; no authority or manuscript reads.
//! The author's work list and its paging live in `crate::author_works`.

use crate::contract::{ApiError, DraftCard};
pub use crate::search::search_key;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DraftSort {
    #[default]
    Recent,
    Title,
}

pub fn visible_drafts(drafts: &[DraftCard], query: &str, sort: DraftSort) -> Vec<DraftCard> {
    let query = search_key(query);
    let mut visible: Vec<_> = drafts
        .iter()
        .filter(|draft| {
            search_key(&display_name(&draft.title, draft.label.as_deref())).contains(&query)
        })
        .cloned()
        .collect();
    if sort == DraftSort::Title {
        visible.sort_by_cached_key(|draft| {
            (
                search_key(&display_name(&draft.title, draft.label.as_deref())),
                draft.work_id.clone(),
            )
        });
    }
    // Recent keeps the provider's updated_at DESC, work_id order (including equal timestamps).
    visible
}

pub fn display_title(title: &str) -> String {
    if title.is_empty() {
        "Chưa đặt tên".to_string()
    } else {
        title.to_string()
    }
}

/// What the author's private lists show (#1106), exactly as the App's `name_key` searches and
/// sorts it: the title, else the stored label, else “Bản nháp mới”. An unknown label (`None`)
/// never invents text from the manuscript.
pub fn display_name(title: &str, label: Option<&str>) -> String {
    if !title.is_empty() {
        title.to_string()
    } else {
        label
            .filter(|label| !label.is_empty())
            .unwrap_or(UNTITLED_DRAFT)
            .to_string()
    }
}

pub const UNTITLED_DRAFT: &str = "Bản nháp mới";

pub use vink_intl::updated_at_label;

/// A failed non-idempotent POST must not turn into an automatic replay. Even 503/500 can
/// follow an uncertain transaction commit. Only explicit pre-write rejections are certain.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum CreateState {
    #[default]
    Ready,
    Pending,
    Rejected(ApiError),
    Uncertain,
    Reconciled,
}

impl CreateState {
    pub fn can_begin(&self) -> bool {
        matches!(
            self,
            Self::Ready | Self::Rejected(ApiError::Invalid { .. }) | Self::Reconciled
        )
    }

    pub fn begin(&mut self) -> bool {
        if !self.can_begin() {
            return false;
        }
        *self = Self::Pending;
        true
    }

    pub fn failed(&mut self, error: ApiError) {
        *self = match error {
            ApiError::Unauthenticated | ApiError::Forbidden | ApiError::Invalid { .. } => {
                Self::Rejected(error)
            }
            _ => Self::Uncertain,
        };
    }

    /// A successful GET permits a deliberate extra create; it cannot prove which POST wrote.
    pub fn reconciled(&mut self) {
        match self {
            Self::Uncertain => *self = Self::Reconciled,
            Self::Rejected(ApiError::Unauthenticated | ApiError::Forbidden) => *self = Self::Ready,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unicode_normalization::UnicodeNormalization;

    fn card(id: &str, title: &str) -> DraftCard {
        DraftCard {
            work_id: id.into(),
            title: title.into(),
            label: None,
            version: 2,
            updated_at: "2026-11-01T08:30:00Z".into(),
        }
    }

    #[test]
    fn vietnamese_search_preserves_source_and_provider_order() {
        let drafts = vec![
            card("b", "Đường về có nắng"),
            card("a", "ĐƯỜNG VỀ CÓ MƯA".nfd().collect::<String>().as_str()),
            card("c", ""),
        ];
        let found = visible_drafts(&drafts, "  duong   ve co ", DraftSort::Recent);
        assert_eq!(
            found.iter().map(|d| d.work_id.as_str()).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert_eq!(found[1].title, drafts[1].title);
        assert_eq!(
            visible_drafts(&drafts, "đường về có mưa", DraftSort::Title)[0].work_id,
            "a"
        );
        assert_eq!(
            visible_drafts(&drafts, "ban nhap moi", DraftSort::Recent)[0].work_id,
            "c"
        );
        // #1106: an untitled draft is found by its stored label, never by its manuscript.
        let labelled = DraftCard {
            label: Some("Mẹ về.".into()),
            ..card("d", "")
        };
        assert_eq!(
            visible_drafts(&[labelled], "me ve", DraftSort::Recent).len(),
            1
        );
        assert_eq!(display_name("", Some("")), UNTITLED_DRAFT);
        assert_eq!(display_name("Tên", Some("Mẹ về.")), "Tên");
        assert!(visible_drafts(&drafts, "biển", DraftSort::Recent).is_empty());
        assert_eq!(
            visible_drafts(&drafts, "", DraftSort::Title)[0].work_id,
            "c"
        );
    }

    #[test]
    fn uncertain_create_needs_reconciliation_and_a_new_intent() {
        for error in [
            ApiError::Network,
            ApiError::Unavailable,
            ApiError::Unexpected { status: 201 },
            ApiError::Unexpected { status: 500 },
        ] {
            let mut state = CreateState::Ready;
            assert!(state.begin());
            assert!(!state.begin());
            state.failed(error);
            assert_eq!(state, CreateState::Uncertain);
            assert!(!state.begin());
            state.reconciled();
            assert_eq!(state, CreateState::Reconciled);
            assert!(state.begin());
        }
    }

    #[test]
    fn explicit_pre_write_rejections_remain_distinct() {
        for error in [
            ApiError::Unauthenticated,
            ApiError::Forbidden,
            ApiError::Invalid { field: None },
        ] {
            let mut state = CreateState::Pending;
            state.failed(error.clone());
            assert_eq!(state, CreateState::Rejected(error));
            let invalid = matches!(state, CreateState::Rejected(ApiError::Invalid { .. }));
            assert_eq!(state.can_begin(), invalid);
            state.reconciled();
            assert!(state.can_begin());
        }
    }
}
