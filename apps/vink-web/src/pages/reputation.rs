use crate::contract::reputation::{Fault, Score};
use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, ExpressiveShape, Icon, IconName, IconSize, Link, LinkVariant,
    LoadingView, ShapeMark, TooltipIconButton,
};

mod board;
pub(super) use board::{RankingBoard, ranking_summary};

#[component]
pub(super) fn ProfileScore(handle: String) -> impl IntoView {
    // The canonical profile is already mounted. Fetch independently after hydration/CSR mount.
    let answer = RwSignal::new(None::<Result<Score, Fault>>);
    let failed = RwSignal::new(false);
    #[cfg(feature = "browser")]
    let retry = {
        let path = StoredValue::new(format!("/api/v1/reputation/authors/{handle}"));
        let flight = crate::read_events::ProjectionFlight::new();
        let load = move |force| {
            let Some(ticket) = flight.begin(force) else {
                return;
            };
            let path = path.get_value();
            leptos::task::spawn_local_scoped_with_cancellation(async move {
                let result = crate::api::reputation_get::<Score>(&path).await;
                if !flight.finish(ticket) {
                    return;
                }
                let hidden = matches!(result, Err(Fault::Disabled | Fault::Hidden));
                let retain = matches!(result, Err(Fault::Network | Fault::Unavailable))
                    && answer.with_untracked(|old| matches!(old, Some(Ok(_))));
                if let Some(active) = document().active_element() {
                    if hidden && active.closest("#profile-an").ok().flatten().is_some() {
                        crate::shell::focus_without_scroll(
                            document().get_element_by_id("author-profile-heading"),
                        );
                    } else if active.id() == "profile-an-retry" && result.is_ok() {
                        crate::shell::focus_without_scroll(
                            document().get_element_by_id("profile-score-heading"),
                        );
                    }
                }
                failed.set(result.is_err() && !hidden);
                if !retain && answer.with_untracked(|old| old.as_ref() != Some(&result)) {
                    answer.set(Some(result));
                }
            });
        };
        crate::read_events::observe_projection(load);
        load(false);
        move || load(false)
    };
    #[cfg(not(feature = "browser"))]
    let retry = || {};
    #[cfg(not(feature = "browser"))]
    let _ = handle;

    view! {
        <Show when=move || !matches!(answer.get(), Some(Err(Fault::Disabled | Fault::Hidden)))>
            <div id="profile-an" class="vk-profile-score" role="group" aria-labelledby="profile-score-heading">
                {move || match answer.get() {
                    None => view! { <LoadingView label="Đang tải Ấn" /> }.into_any(),
                    Some(Ok(score)) => view! {
                        <div class="vk-profile-metric__value">
                            <ShapeMark shape=ExpressiveShape::Cookie icon=IconName::PenFlight glyph=true />
                            <strong class="vk-profile-metric__number vk-profile-score__number tabular-nums">
                                {vink_intl::format_vi_count(score.score)}
                            </strong>
                        </div>
                    }.into_any(),
                    Some(Err(_)) => ().into_any(),
                }}
                <Show when=move || failed.get()>
                    <div class="vk-profile-score__failure">
                        <p role="status">"Chưa tải được Ấn lúc này."</p>
                        <Button id="profile-an-retry" variant=ButtonVariant::Tonal on_press=move |_| retry()>"Thử lại"</Button>
                    </div>
                </Show>
                <div class="vk-profile-score__actions">
                    <div class="vk-profile-score__label">
                        <span id="profile-score-heading" class="vk-profile-metric__label" tabindex="-1">"Ấn"</span>
                        <TooltipIconButton id="profile-an-help" icon=IconName::Info
                            label="Giới thiệu về Ấn"
                            tooltip="Ấn từ Thấm và Ưng. Mốc đầu: 1.000."
                            touch_disclosure=true compact=true fallback_dialog=true />
                    </div>
                    <Link variant=LinkVariant::Standalone class:vk-profile-score__ranking=true
                        href=crate::discovery::ExploreMode::RANKING_HREF>
                        <span>"Xếp hạng"</span>
                        <Icon name=IconName::ExpandMore size=IconSize::Small />
                    </Link>
                </div>
            </div>
        </Show>
    }
}
