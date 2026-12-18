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

impl StatusFilter {
    const fn new(value: &'static str, label: &'static str) -> Self {
        Self { value, label }
    }

    pub const ALL: Self = Self::new("all", "Mọi trạng thái");
    /// The author's view of review: “chờ duyệt” also covers a revision handed to a reviewer.
    /// “Có bản sửa” and “Chưa có bản công khai” stay row labels, not filters.
    pub const OPTIONS: [Self; 6] = [
        Self::ALL,
        Self::new("private", "Chỉ mình tôi"),
        Self::new("published", "Đã đăng"),
        Self::new("pending", "Chờ duyệt"),
        Self::new("rejected", "Không được duyệt"),
        Self::new("hidden", "Đã ẩn"),
    ];
}
