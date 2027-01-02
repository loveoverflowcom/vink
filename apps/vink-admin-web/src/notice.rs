//! What a page says about itself: a state that takes the whole page, and the outcome of the last
//! action. The words and what “Đọc lại” does belong to the page.

use leptos::prelude::*;
use vink_ui::{
    Heading, HeadingLevel, IconName, InlineNotice, LinkButton, RecoveryAction, RecoveryIntent, Tone,
};

/// A state that takes the whole page, or a whole list with `level` H2: what happened, at most one sentence, the way out.
#[component]
pub fn PageState(
    icon: IconName,
    title: &'static str,
    title_id: &'static str,
    #[prop(default = HeadingLevel::H1)] level: HeadingLevel,
    /// Something failed, as opposed to something being gone.
    #[prop(optional)]
    failed: bool,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="vk-admin-page-state">
            <span class="vk-admin-page-state__icon" data-failed=failed.then_some("true") aria-hidden="true">
                <vink_ui::Icon name=icon />
            </span>
            <Heading level id=title_id attr:tabindex="-1">{title}</Heading>
            {children()}
        </div>
    }
}

#[component]
pub fn NotFound() -> impl IntoView {
    view! {
        <section id="not-found-page" class="vk-admin-page" aria-labelledby="admin-page-title">
            <PageState icon=IconName::ExploreOutline title="Không tìm thấy trang này" title_id="admin-page-title">
                <LinkButton attr:id="not-found-home" href="/">"Về Tổng quan"</LinkButton>
            </PageState>
        </section>
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActionNotice {
    pub tone: Tone,
    pub message: String,
    pub reconcile: bool,
}

#[component]
pub fn ActionNoticeView(
    id: &'static str,
    #[prop(into)] notice: Signal<Option<ActionNotice>>,
    /// The page already says what needs reading again.
    #[prop(optional, into)]
    quiet: Signal<bool>,
    on_reconcile: Callback<()>,
) -> impl IntoView {
    view! {
        <div id=id role="status" aria-live="polite">
            {move || notice.get().filter(|n| !(n.reconcile && quiet.get())).map(|n| {
                if n.reconcile {
                    view! {
                        <InlineNotice
                            tone=n.tone
                            message=n.message
                            action=RecoveryAction {
                                intent: RecoveryIntent::Reconcile,
                                label: "Đọc lại".into(),
                            }
                            on_recover=move |_| on_reconcile.run(())
                        />
                    }
                    .into_any()
                } else {
                    view! { <InlineNotice tone=n.tone message=n.message /> }.into_any()
                }
            })}
        </div>
    }
}
