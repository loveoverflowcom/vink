use leptos::prelude::*;
use leptos_meta::{Meta, Title};
use vink_ui::BackLink;

use crate::account::Session;
use crate::contract::collections::Command;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::collections::Metadata;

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
}
