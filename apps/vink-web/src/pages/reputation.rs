use crate::contract::reputation::{Fault, Score};
use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, ExpressiveShape, Icon, IconName, IconSize, Link, LinkVariant,
    LoadingIndicator, ShapeMark, TooltipIconButton,
};

mod board;
pub(super) use board::{RankingBoard, ranking_summary};

#[component]
pub(super) fn ProfileScore(handle: String) -> impl IntoView {
    // The canonical profile is already mounted. Fetch independently after hydration/CSR mount.
    let answer = RwSignal::new(None::<Result<Score, Fault>>);
    let revision = RwSignal::new(0u64);
    let retry = move || {
        answer.set(None);
        revision.update(|n| *n += 1);
    };
    #[cfg(feature = "browser")]
    {
        let path = format!("/api/v1/reputation/authors/{handle}");
        crate::read_events::observe(move || {
            if crate::read_events::visible() {
                retry();
            }
        });
        Effect::new(move |_| {
            let stamp = revision.get();
            let path = path.clone();
            leptos::task::spawn_local_scoped_with_cancellation(async move {
                let result = crate::api::reputation_get::<Score>(&path).await;
                if revision.try_get_untracked() == Some(stamp) {
                    let hiding_focused_score =
                        matches!(result, Err(Fault::Disabled | Fault::Hidden))
                            && document().active_element().is_some_and(|active| {
                                active.closest("#profile-an").ok().flatten().is_some()
                            });
                    answer.set(Some(result));
                    if hiding_focused_score {
                        super::focus_recovery("author-profile-heading");
                    }
                }
            });
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = handle;

    view! {
        <Show when=move || !matches!(answer.get(), Some(Err(Fault::Disabled | Fault::Hidden)))>
            <div id="profile-an" class="vk-profile-score" role="group" aria-labelledby="profile-score-heading">
                {move || match answer.get() {
                    None => view! { <LoadingIndicator label="Đang tải Ấn" /> }.into_any(),
                    Some(Ok(score)) => view! {
                        <div class="vk-profile-metric__value">
                            <ShapeMark shape=ExpressiveShape::Cookie icon=IconName::PenFlight glyph=true />
                            <strong class="vk-profile-metric__number vk-profile-score__number tabular-nums">
                                {vink_intl::format_vi_count(score.score)}
                            </strong>
                        </div>
                    }.into_any(),
                    Some(Err(_)) => view! {
                        <div class="vk-profile-score__failure">
                            <p role="status">"Chưa tải được Ấn lúc này."</p>
                            <Button id="profile-an-retry" variant=ButtonVariant::Tonal on_press=move |_| {
                                super::focus_recovery("profile-score-heading");
                                retry();
                            }>"Thử lại"</Button>
                        </div>
                    }.into_any(),
                }}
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
