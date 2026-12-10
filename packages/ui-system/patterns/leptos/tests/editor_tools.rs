//! The Editor R4 save bar must keep a visible save-focus destination, one live readout and the
//! caller's save action outside the disclosure. Browser checks own geometry and actual focus.
//! Saving is quiet (#593 AC-12): an empty status keeps the live region but shows nothing.
use leptos::prelude::*;
use vink_patterns::EditorToolbar;
use vink_ui::{Button, ButtonVariant};

fn render(with_action: bool) -> String {
    Owner::new().with(|| {
        let save_action = with_action.then(|| -> ChildrenFn {
            std::sync::Arc::new(|| {
                view! { <Button id="save" variant=ButtonVariant::Filled>"Lưu"</Button> }.into_any()
            })
        });
        match save_action {
            Some(save_action) => view! {
                <EditorToolbar status="Chưa lưu chữ" status_token="unsaved"
                    status_detail="Thay đổi chữ trên trang này chưa được lưu lên máy chủ."
                    save_action />
            }
            .to_html(),
            None => view! {
                <EditorToolbar status="" status_token="saved"
                    status_detail="Phiên bản 2 trên máy chủ." />
            }
            .to_html(),
        }
    })
}

#[test]
fn one_native_details_disclosure_and_one_live_readout() {
    let html = render(false);
    assert_eq!(html.matches("id=\"editor-save-details\"").count(), 1);
    assert_eq!(
        html.matches("<details").count(),
        1,
        "no hidden nested summary: {html}"
    );
    assert_eq!(html.matches("role=\"status\"").count(), 1);
    assert_eq!(html.matches("aria-live=\"polite\"").count(), 1);
    assert!(!html.contains("role=\"menu"));
    assert!(!html.contains(" open"), "details start closed: {html}");
    assert!(html.contains("aria-label=\"Chi tiết lưu\""), "{html}");
    assert!(html.contains("Phiên bản 2 trên máy chủ."), "{html}");
    // #1007 AC-03: the trigger explains save state; it must not look like the ⋮ of Quản lý
    // or a “…” overflow menu, and its icon adds nothing to the accessible name.
    let summary = &html[html.find("<summary").unwrap()..html.find("</summary>").unwrap()];
    assert!(summary.contains("data-icon=\"info-outline\""), "{summary}");
    assert!(summary.contains("aria-hidden=\"true\""), "{summary}");
    assert!(
        !summary.contains('…') && !summary.contains("more-vert") && !summary.contains('⋮'),
        "{summary}"
    );
    assert!(
        !html.contains("Xem trước") && !html.contains("Thêm"),
        "no legacy tools: {html}"
    );
}

#[test]
fn the_save_action_stays_in_the_slot_before_the_disclosure() {
    let html = render(true);
    let slot = html.find("id=\"save-slot\"").unwrap();
    let save = html.find("id=\"save\"").unwrap();
    let details = html.find("<details").unwrap();
    assert!(slot < save && save < details, "{html}");
    assert_eq!(html.matches("role=\"status\"").count(), 1);
}

fn render_status(
    status: &'static str,
    token: &'static str,
    problem: Option<&'static str>,
) -> String {
    Owner::new().with(|| {
        view! {
            <EditorToolbar status=status status_token=token
                status_problem=Signal::stored(problem.map(str::to_string))
                status_detail="Chi tiết." />
        }
        .to_html()
    })
}

#[test]
fn a_clean_save_is_silent_but_keeps_the_live_region_and_truthful_state() {
    let html = render_status("", "saved", None);
    assert_eq!(html.matches("role=\"status\"").count(), 1, "{html}");
    assert!(html.contains("data-status=\"saved\""), "{html}");
    assert_eq!(html.matches("data-quiet=\"true\"").count(), 2, "{html}");
    assert!(
        !html.contains("vk-save-slot__icon"),
        "no success icon: {html}"
    );
    assert!(!html.contains("Đã lưu"), "no success copy: {html}");
}

#[test]
fn problems_keep_their_readout_and_icon() {
    for (status, token, problem) in [
        ("Chưa lưu được", "failed", Some("rejected")),
        ("Chưa lưu được", "failed", Some("uncertain")),
        ("Xung đột", "conflict", Some("conflict")),
    ] {
        let html = render_status(status, token, problem);
        assert!(html.contains(status), "{html}");
        assert!(html.contains("vk-save-slot__icon"), "{token}: {html}");
        assert!(!html.contains("data-quiet"), "{token}: {html}");
    }
    let unsaved = render_status("Chưa lưu", "unsaved", None);
    assert!(unsaved.contains("Chưa lưu") && !unsaved.contains("vk-save-slot__icon"));
}
