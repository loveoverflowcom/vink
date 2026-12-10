use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::BackLink;

use crate::account::Session;
use crate::contract::collections::{Audience, Command, Review};

#[cfg(feature = "browser")]
mod browser;

#[component]
pub fn DeskCollections() -> AnyView {
    super::super::ResponseStatus::capture().set_no_store();
    let session = Session::current();
    view! {
        <Title text="Bộ sưu tập · Bàn viết — Vink" />
        <Meta name="robots" content="noindex" />
        <section class="vk-collections vk-collections--desk" aria-label="Bộ sưu tập của bạn">
            <Show when=move || session.profile_scope.with(Option::is_none)>
                <DeskBack />
                <WorkspaceTitle />
                <super::super::desk::DeskSession session />
                <noscript><p>"Bộ sưu tập riêng cần JavaScript."</p></noscript>
            </Show>
            <For each=move || session.profile_scope.get() key=Clone::clone
                children=move |scope| private_workspace(session, scope) />
        </section>
    }
    .into_any()
}

#[component]
fn WorkspaceTitle() -> impl IntoView {
    view! { <h1 id="desk-collections-title" class="vk-ui-heading vk-ui-type-page-title" tabindex="-1">"Bộ sưu tập"</h1> }
}

#[component]
fn DeskBack() -> impl IntoView {
    view! { <BackLink href="/ban-viet" label="Bàn viết" show_destination=true /> }
}

fn private_workspace(_session: Session, _scope: String) -> impl IntoView {
    #[cfg(feature = "browser")]
    return view! { <browser::Workspace session=_session scope=_scope /> };

    #[cfg(not(feature = "browser"))]
    view! { <DeskBack /><WorkspaceTitle /> }
}

/// What the detail header says about readers, after the member count (#987).
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AudienceLine {
    /// Plain text after “N tác phẩm · ”.
    Scope(&'static str),
    /// A request still in review: a chip, so it never reads as already public.
    Pending(&'static str),
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
impl AudienceLine {
    fn text(self) -> &'static str {
        match self {
            Self::Scope(text) | Self::Pending(text) => text,
        }
    }

    fn is_pending(self) -> bool {
        matches!(self, Self::Pending(_))
    }
}

/// Audience is the owner's intent under COL-02. Only an approved request is called
/// “Công khai”; the other review outcomes keep the sentence that says what to do next.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn audience_line(audience: &Audience, review: &Review) -> AudienceLine {
    match (audience, review) {
        (Audience::Private, _) => AudienceLine::Scope("Chỉ mình tôi"),
        (Audience::Public, Review::Approved) => AudienceLine::Scope("Công khai"),
        (Audience::Public, Review::Pending) => AudienceLine::Pending("Chờ duyệt để công khai"),
        (Audience::Public, Review::Idle) => {
            AudienceLine::Scope("Đang ẩn. Hãy gửi tên và mô tả mới để duyệt.")
        }
        (Audience::Public, Review::Rejected) => {
            AudienceLine::Scope("Tên hoặc mô tả chưa được duyệt")
        }
        (Audience::Public, Review::Retryable) => {
            AudienceLine::Scope("Chưa kiểm duyệt được. Có thể gửi lại.")
        }
    }
}

/// The snackbar sentence for a write the App confirmed (#986): it names that operation. `None`
/// as the command is a create. A confirmed request to publish shows nothing here because its
/// pending status sits beside the collection. A receipt that changed nothing keeps one sentence.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn receipt_notice(command: Option<&Command>, applied: bool) -> Option<&'static str> {
    if !applied {
        return Some("Bộ sưu tập đã ở trạng thái yêu cầu.");
    }
    match command {
        None => Some("Đã tạo bộ sưu tập"),
        Some(Command::Edit { .. }) => Some("Đã lưu tên và mô tả"),
        Some(Command::Reorder { .. }) => Some("Đã đổi thứ tự"),
        Some(Command::Add { .. }) => Some("Đã thêm vào bộ"),
        Some(Command::Remove { .. }) => Some("Đã bỏ khỏi bộ"),
        Some(Command::Delete) => Some("Đã xóa bộ sưu tập"),
        Some(Command::MakePrivate) => Some("Đã chuyển về Chỉ mình tôi"),
        Some(Command::RequestPublic { .. }) => None,
    }
}

/// A reorder refused because the order changed elsewhere (#989). The App kept the newer order
/// and the editor re-reads it, so this is news about the list, not a failed save to retry.
/// Metadata conflicts keep their error: the owner's unsaved text needs a decision.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn order_conflict(command: Option<&Command>, error: &crate::contract::ApiError) -> bool {
    use crate::contract::ApiError;
    matches!(command, Some(Command::Reorder { .. }))
        && matches!(
            error,
            ApiError::VersionConflict { .. } | ApiError::SnapshotConflict { .. }
        )
}

/// How one of the owner's works shows in the add dialog (#988). Only membership the App
/// confirmed turns a row into a check; a press alone keeps the locked add button until then.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickState {
    Addable,
    /// Added from this opening of the dialog.
    Added,
    /// Already a member when the dialog opened, or added elsewhere.
    AlreadyIn,
}

#[cfg_attr(not(feature = "browser"), allow(dead_code))]
impl PickState {
    fn of(member: bool, requested_here: bool) -> Self {
        match (member, requested_here) {
            (false, _) => Self::Addable,
            (true, true) => Self::Added,
            (true, false) => Self::AlreadyIn,
        }
    }

    fn label(self) -> Option<&'static str> {
        match self {
            Self::Addable => None,
            Self::Added => Some("Đã thêm"),
            Self::AlreadyIn => Some("Đã trong bộ"),
        }
    }
}

/// The list label in the add dialog: the newest works until the owner types a search. These are
/// the owner's own works by date, never suggestions.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn pick_heading(query: &str) -> &'static str {
    if crate::search::search_key(query).is_empty() {
        "Gần đây"
    } else {
        "Kết quả"
    }
}

/// The sentence for an empty add-dialog list, by case (#988 AC-02).
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn pick_empty(query: &str) -> String {
    let query = query.trim();
    if crate::search::search_key(query).is_empty() {
        "Bạn chưa có tác phẩm nào.".into()
    } else {
        format!("Không có tác phẩm nào khớp “{query}”.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::collections::Metadata;

    #[test]
    fn only_an_approved_request_reads_public() {
        let reviews = [
            Review::Idle,
            Review::Pending,
            Review::Approved,
            Review::Rejected,
            Review::Retryable,
        ];
        for review in &reviews {
            assert_eq!(
                audience_line(&Audience::Private, review),
                AudienceLine::Scope("Chỉ mình tôi"),
                "a private collection stays private whatever its last review"
            );
            let public = audience_line(&Audience::Public, review);
            assert_eq!(
                public.text() == "Công khai",
                *review == Review::Approved,
                "{review:?}"
            );
            assert_eq!(
                public.is_pending(),
                *review == Review::Pending,
                "{review:?}"
            );
        }
        assert_eq!(
            audience_line(&Audience::Public, &Review::Pending),
            AudienceLine::Pending("Chờ duyệt để công khai")
        );
    }

    #[test]
    fn each_confirmed_write_names_its_own_operation() {
        let work = || "work-1".to_string();
        let cases = [
            (None, "Đã tạo bộ sưu tập"),
            (
                Some(Command::Edit {
                    expected_metadata_version: 1,
                    metadata: Metadata {
                        name: "Tên".into(),
                        description: None,
                    },
                }),
                "Đã lưu tên và mô tả",
            ),
            (
                Some(Command::Reorder {
                    expected_order_version: 2,
                    work_ids: vec![work()],
                }),
                "Đã đổi thứ tự",
            ),
            (Some(Command::Add { work_id: work() }), "Đã thêm vào bộ"),
            (Some(Command::Remove { work_id: work() }), "Đã bỏ khỏi bộ"),
            (Some(Command::Delete), "Đã xóa bộ sưu tập"),
            (Some(Command::MakePrivate), "Đã chuyển về Chỉ mình tôi"),
        ];
        for (command, sentence) in &cases {
            assert_eq!(receipt_notice(command.as_ref(), true), Some(*sentence));
            assert_eq!(
                receipt_notice(command.as_ref(), false),
                Some("Bộ sưu tập đã ở trạng thái yêu cầu."),
                "a receipt that changed nothing keeps one sentence"
            );
        }
        let sentences: std::collections::BTreeSet<_> = cases.iter().map(|(_, s)| s).collect();
        assert_eq!(
            sentences.len(),
            cases.len(),
            "no two operations share a sentence"
        );
        let publish = Command::RequestPublic {
            expected_metadata_version: 3,
        };
        assert_eq!(
            receipt_notice(Some(&publish), true),
            None,
            "pending review is shown beside the collection, not in a snackbar"
        );
    }

    #[test]
    fn add_dialog_rows_check_only_confirmed_members() {
        assert_eq!(PickState::of(false, false), PickState::Addable);
        assert_eq!(
            PickState::of(false, true),
            PickState::Addable,
            "a press before the App confirms keeps the (locked) add button"
        );
        assert_eq!(PickState::of(true, true).label(), Some("Đã thêm"));
        assert_eq!(PickState::of(true, false).label(), Some("Đã trong bộ"));
        assert_eq!(PickState::Addable.label(), None);
    }

    #[test]
    fn add_dialog_copy_follows_the_search() {
        for blank in ["", "   ", "\u{301}"] {
            assert_eq!(pick_heading(blank), "Gần đây", "{blank:?}");
            assert_eq!(pick_empty(blank), "Bạn chưa có tác phẩm nào.");
        }
        assert_eq!(pick_heading("mưa"), "Kết quả");
        assert_eq!(
            pick_empty("  Mưa phố  "),
            "Không có tác phẩm nào khớp “Mưa phố”."
        );
    }

    #[test]
    fn only_a_reorder_conflict_becomes_order_news() {
        use crate::contract::ApiError;
        let reorder = Command::Reorder {
            expected_order_version: 4,
            work_ids: vec!["work-1".into()],
        };
        let version = ApiError::VersionConflict { current_version: 5 };
        assert!(order_conflict(Some(&reorder), &version));
        assert!(!order_conflict(Some(&reorder), &ApiError::NotFound));
        assert!(!order_conflict(Some(&reorder), &ApiError::Network));
        let edit = Command::Edit {
            expected_metadata_version: 1,
            metadata: Metadata {
                name: "Tên".into(),
                description: None,
            },
        };
        assert!(
            !order_conflict(Some(&edit), &version),
            "a metadata conflict keeps its error for the unsaved text"
        );
        assert!(!order_conflict(None, &version));
    }
}
