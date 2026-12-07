//! On-demand standalone CSR views. State and data stay owned by the mounted page.
use leptos::{prelude::*, wasm_split::SplitLoaderError};

type Render = fn() -> AnyView;

#[leptos::wasm_split::wasm_split(editor, wasm_split_path = ::leptos::wasm_split, fallible)]
fn load_editor() -> Result<Render, SplitLoaderError> {
    Ok(|| crate::pages::DraftEditor().into_any())
}

pub(super) fn editor() -> impl IntoView {
    deferred(load_editor)
}

fn deferred<F: Future<Output = Result<Render, SplitLoaderError>> + 'static>(
    load: impl Fn() -> F + 'static,
) -> impl IntoView {
    let page = LocalResource::new(move || {
        let next = load();
        async move { next.await.ok() }
    });
    move || match page.get() {
        None => view! { <crate::ui::PendingRead label="Đang mở trang…" /> }.into_any(),
        Some(Some(render)) => render(),
        Some(None) => view! {
            <crate::ui::empty_state::ReadFailure
                message="Không tải được trang. Kiểm tra kết nối rồi thử lại."
                retry=Callback::new(move |()| {
                    crate::pages::focus_recovery("noi-dung");
                    page.refetch();
                }) />
        }
        .into_any(),
    }
}
