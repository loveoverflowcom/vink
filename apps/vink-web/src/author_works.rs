//! The author's work list on Bàn viết. A work can lack a draft, so the list reads works.
//! Bounded paging and read state only: no transport, DOM, focus or draft creation.

pub mod paging;
pub mod read_state;

/// A single selection. The same work can match more than one of these labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatusFilter {
    pub(crate) value: &'static str,
    pub(crate) label: &'static str,
}

impl Default for StatusFilter {
    fn default() -> Self {
        Self::ALL
    }
}

impl StatusFilter {
    const fn new(value: &'static str, label: &'static str) -> Self {
        Self { value, label }
    }

    pub const ALL: Self = Self::new("all", "Mọi trạng thái");
    /// The author's view of review: “chờ duyệt” also covers a revision handed to a reviewer.
    /// “Có bản sửa” and “Chưa có bản công khai” stay row labels, not filters. The tab already
    /// says “Đã đăng”, so the filter only narrows inside it (VDR-DESK-TABS@r1).
    pub const OPTIONS: [Self; 5] = [
        Self::ALL,
        Self::new("private", "Chỉ mình tôi"),
        Self::new("pending", "Chờ duyệt"),
        Self::new("rejected", "Không được duyệt"),
        Self::new("hidden", "Đã ẩn"),
    ];
}

/// Bàn viết tabs (VDR-DESK-TABS@r1). “Đã đăng” (ever public, or hidden by moderation) comes
/// first and is the default; name search and the status filter belong to it only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeskTab {
    Published,
    Drafts,
}

impl DeskTab {
    pub const ALL: [Self; 2] = [Self::Published, Self::Drafts];

    /// The closed value shared by the API parameter and the page URL (`?tab=`).
    pub const fn value(self) -> &'static str {
        match self {
            Self::Published => "published",
            Self::Drafts => "drafts",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Published => "Đã đăng",
            Self::Drafts => "Bản nháp",
        }
    }

    /// An absent or unknown `?tab=` opens “Đã đăng”.
    pub fn from_query(value: Option<&str>) -> Self {
        match value {
            Some("drafts") => Self::Drafts,
            _ => Self::Published,
        }
    }

    /// Only “Đã đăng” searches and filters; the drafts tab always reads its whole list.
    pub const fn filters(self) -> bool {
        matches!(self, Self::Published)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_published_tab_is_the_default_and_the_only_filtered_one() {
        assert_eq!(DeskTab::from_query(None), DeskTab::Published);
        assert_eq!(DeskTab::from_query(Some("x")), DeskTab::Published);
        assert_eq!(DeskTab::from_query(Some("drafts")), DeskTab::Drafts);
        assert!(DeskTab::Published.filters());
        assert!(!DeskTab::Drafts.filters());
        assert!(StatusFilter::OPTIONS.iter().all(|f| f.value != "published"));
    }
}
