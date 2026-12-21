use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::{BackLink, IconName, MenuItem};

use crate::account::Session;
use crate::contract::collections::{Audience, Command, Review};

#[cfg(feature = "browser")]
mod browser;

#[component]
pub fn DeskCollections() -> AnyView {
    super::super::ResponseStatus::capture().set_private_headers();
    let session = Session::current();
    view! {
        <Title text="Tuyển tập · Bàn viết — Vink" />
        <Meta name="robots" content=crate::routes::PRIVATE_ROBOTS_CONTENT />
        <section class="vk-collections vk-collections--desk" aria-label="Tuyển tập của bạn">
            <Show when=move || session.profile_scope.with(Option::is_none)>
                <DeskBack />
                <WorkspaceTitle />
                <super::super::desk::DeskSession session />
                <noscript><p>"Tuyển tập riêng cần JavaScript."</p></noscript>
            </Show>
            <For each=move || session.profile_scope.get() key=Clone::clone
                children=move |scope| private_workspace(session, scope) />
        </section>
    }
    .into_any()
}

#[component]
fn WorkspaceTitle() -> impl IntoView {
    view! { <h1 id="desk-collections-title" class="vk-ui-heading vk-ui-type-page-title" tabindex="-1">"Tuyển tập"</h1> }
}

#[component]
fn DeskBack() -> impl IntoView {
    view! { <BackLink href=crate::routes::DESK_PATH label="Bàn viết" show_destination=true /> }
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
        return Some("Tuyển tập đã ở trạng thái yêu cầu.");
    }
    match command {
        None => Some("Đã tạo tuyển tập"),
        Some(Command::Edit { .. }) => Some("Đã lưu tên và mô tả"),
        Some(Command::Reorder { .. }) => Some("Đã đổi thứ tự"),
        Some(Command::Add { .. }) => Some("Đã thêm vào tuyển tập"),
        Some(Command::Remove { .. }) => Some("Đã bỏ khỏi tuyển tập"),
        Some(Command::Delete) => Some("Đã xóa tuyển tập"),
        Some(Command::MakePrivate) => Some("Đã chuyển về Chỉ mình tôi"),
        Some(Command::RequestPublic { .. }) => None,
    }
}

/// What the ⋮ Tùy chọn menu of a collection asks for (#990).
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CollectionOption {
    RequestPublic,
    MakePrivate,
    ReloadReview,
    Delete,
}

/// #990 (CHOICE-C): the Tùy chọn menu for the owner's audience request and its review, in the
/// order of the former inline region. A request in review keeps its item, disabled; deleting
/// comes last, after a separator. `locked` (a write or read in flight, an open edit) disables
/// every item without hiding it.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn collection_options(
    audience: &Audience,
    review: &Review,
    locked: bool,
) -> Vec<MenuItem<CollectionOption>> {
    let in_review = matches!(review, Review::Pending);
    let request = match review {
        Review::Approved => "Kiểm tra lại yêu cầu công khai",
        Review::Rejected | Review::Retryable => "Gửi lại để duyệt",
        Review::Idle | Review::Pending => "Gửi duyệt để công khai",
    };
    let mut items = vec![
        MenuItem::new("request-public", request, CollectionOption::RequestPublic)
            .icon(IconName::PublicOutline)
            .disabled(locked || in_review),
    ];
    if matches!(audience, Audience::Public) {
        items.push(
            MenuItem::new(
                "make-private",
                "Chuyển về Chỉ mình tôi",
                CollectionOption::MakePrivate,
            )
            .icon(IconName::LockOutline)
            .disabled(locked),
        );
    }
    if in_review {
        items.push(
            MenuItem::new(
                "reload-review",
                "Tải lại trạng thái",
                CollectionOption::ReloadReview,
            )
            .icon(IconName::Refresh)
            .disabled(locked),
        );
    }
    items.push(
        MenuItem::new("delete", "Xóa tuyển tập…", CollectionOption::Delete)
            .icon(IconName::DeleteOutline)
            .danger()
            .separated()
            .disabled(locked),
    );
    items
}

/// What the delete Dialog says goes and what stays (#990 AC-02): the collection and its order
/// go; the member works stay on Bàn viết.
#[cfg_attr(not(feature = "browser"), allow(dead_code))]
fn delete_scope(members: usize) -> String {
    if members == 0 {
        "Tuyển tập chưa có tác phẩm nào.".into()
    } else {
        format!("Tuyển tập và thứ tự bị xóa. {members} tác phẩm vẫn còn trên Bàn viết.")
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
            Self::AlreadyIn => Some("Đã có trong tuyển tập"),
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

#[cfg(any(feature = "browser", test))]
fn listing_description(description: Option<String>, count: Option<usize>) -> Option<String> {
    description
        .filter(|text| !text.trim().is_empty())
        .or_else(|| {
            count.map(|n| match n {
                0 => "Chưa có tác phẩm".to_owned(),
                _ => format!("{n} tác phẩm"),
            })
        })
}

#[cfg(test)]
mod tests {
    #[test]
    fn owner_description_precedes_count_and_missing_is_not_zero() {
        use super::listing_description as line;
        assert_eq!(
            line(Some("Vô đề".into()), Some(1)).as_deref(),
            Some("Vô đề")
        );
        assert_eq!(line(None, None), None);
        assert_eq!(line(None, Some(0)).as_deref(), Some("Chưa có tác phẩm"));
        assert_eq!(
            line(Some(" ".into()), Some(3)).as_deref(),
            Some("3 tác phẩm")
        );
    }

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
            (None, "Đã tạo tuyển tập"),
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
            (
                Some(Command::Add { work_id: work() }),
                "Đã thêm vào tuyển tập",
            ),
            (
                Some(Command::Remove { work_id: work() }),
                "Đã bỏ khỏi tuyển tập",
            ),
            (Some(Command::Delete), "Đã xóa tuyển tập"),
            (Some(Command::MakePrivate), "Đã chuyển về Chỉ mình tôi"),
        ];
        for (command, sentence) in &cases {
            assert_eq!(receipt_notice(command.as_ref(), true), Some(*sentence));
            assert_eq!(
                receipt_notice(command.as_ref(), false),
                Some("Tuyển tập đã ở trạng thái yêu cầu."),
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
        assert_eq!(
            PickState::of(true, false).label(),
            Some("Đã có trong tuyển tập")
        );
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

    /// One line per item: label, then `disabled` and `danger` marks; `—` is the separator.
    fn options(audience: Audience, review: Review, locked: bool) -> Vec<String> {
        collection_options(&audience, &review, locked)
            .into_iter()
            .flat_map(|item| {
                let mut line = item.label.clone();
                if item.disabled {
                    line.push_str(" [disabled]");
                }
                if item.tone == vink_ui::MenuTone::Danger {
                    line.push_str(" [danger]");
                }
                item.separated
                    .then(|| "—".to_string())
                    .into_iter()
                    .chain([line])
            })
            .collect()
    }

    #[test]
    fn options_menu_follows_the_review_state() {
        assert_eq!(
            options(Audience::Private, Review::Idle, false),
            ["Gửi duyệt để công khai", "—", "Xóa tuyển tập… [danger]"]
        );
        assert_eq!(
            options(Audience::Public, Review::Pending, false),
            [
                "Gửi duyệt để công khai [disabled]",
                "Chuyển về Chỉ mình tôi",
                "Tải lại trạng thái",
                "—",
                "Xóa tuyển tập… [danger]",
            ],
            "a request in review keeps its item, disabled, and offers a re-read"
        );
        assert_eq!(
            options(Audience::Public, Review::Approved, false),
            [
                "Kiểm tra lại yêu cầu công khai",
                "Chuyển về Chỉ mình tôi",
                "—",
                "Xóa tuyển tập… [danger]",
            ]
        );
        for review in [Review::Rejected, Review::Retryable] {
            assert_eq!(
                options(Audience::Private, review, false),
                ["Gửi lại để duyệt", "—", "Xóa tuyển tập… [danger]"]
            );
        }
        assert_eq!(
            options(Audience::Public, Review::Idle, true),
            [
                "Gửi duyệt để công khai [disabled]",
                "Chuyển về Chỉ mình tôi [disabled]",
                "—",
                "Xóa tuyển tập… [disabled] [danger]",
            ],
            "a write in flight or an open edit locks every item without hiding it"
        );
        let keys: Vec<_> = collection_options(&Audience::Public, &Review::Pending, false)
            .into_iter()
            .map(|item| (item.key, item.intent))
            .collect();
        assert_eq!(
            keys,
            [
                ("request-public".into(), CollectionOption::RequestPublic),
                ("make-private".into(), CollectionOption::MakePrivate),
                ("reload-review".into(), CollectionOption::ReloadReview),
                ("delete".into(), CollectionOption::Delete),
            ]
        );
        // M4 (#1019): every item leads with an icon, so labels line up; delete is the trash.
        let icons: Vec<_> = collection_options(&Audience::Public, &Review::Pending, false)
            .into_iter()
            .map(|item| item.icon)
            .collect();
        assert_eq!(
            icons,
            [
                Some(IconName::PublicOutline),
                Some(IconName::LockOutline),
                Some(IconName::Refresh),
                Some(IconName::DeleteOutline),
            ]
        );
    }

    #[test]
    fn delete_dialog_names_what_stays() {
        assert_eq!(
            delete_scope(3),
            "Tuyển tập và thứ tự bị xóa. 3 tác phẩm vẫn còn trên Bàn viết."
        );
        assert_eq!(delete_scope(0), "Tuyển tập chưa có tác phẩm nào.");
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
