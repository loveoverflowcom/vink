use crate::contract::reputation::{Fault, Score};
use leptos::prelude::*;
use vink_ui::{Button, ButtonVariant, Icon, IconName, IconSize, LoadingView, TooltipTextButton};

const HELP: &str = "Ấn từ Thấm và Ưng. Mốc đầu: 1.000.";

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
                    if hidden
                        && active
                            .closest("#profile-an, #profile-rank")
                            .ok()
                            .flatten()
                            .is_some()
                    {
                        crate::shell::focus_without_scroll(
                            document().get_element_by_id("author-profile-heading"),
                        );
                    } else if (active.id() == "profile-an-retry" && result.is_ok())
                        || (active.id() == "profile-rank"
                            && matches!(result, Ok(Score { rank: None, .. })))
                    {
                        crate::shell::focus_without_scroll(
                            document().get_element_by_id("profile-an-help"),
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

    let rank = move || match answer.get() {
        Some(Ok(Score { rank: Some(n), .. })) => Some(n),
        _ => None,
    };

    view! {
        <Show when=move || !matches!(answer.get(), Some(Err(Fault::Disabled | Fault::Hidden)))>
            <div id="profile-an" class="vk-profile-score" role="group" aria-labelledby="profile-an-help">
                {move || match answer.get() {
                    None => view! { <LoadingView label="Đang tải Ấn" /> }.into_any(),
                    Some(Ok(score)) => view! {
                        <strong class="vk-profile-metric__number vk-profile-score__number tabular-nums">
                            {vink_intl::format_vi_count(score.score)}
                        </strong>
                    }.into_any(),
                    Some(Err(_)) => ().into_any(),
                }}
                <Show when=move || failed.get()>
                    <div class="vk-profile-score__failure">
                        <p role="status">"Chưa tải được Ấn lúc này."</p>
                        <Button id="profile-an-retry" variant=ButtonVariant::Tonal on_press=move |_| retry()>"Thử lại"</Button>
                    </div>
                </Show>
                // The term is its own explanation trigger: no separate info icon in the metric row.
                // Where the tooltip cannot be placed, activation opens the same text as a dialog.
                <span class="vk-profile-score__term">
                    <TooltipTextButton id="profile-an-help" label="Ấn" tooltip=HELP
                        dialog_title="Giới thiệu về Ấn" touch_disclosure=true compact=true fallback_dialog=true />
                </span>
            </div>
            <Show when=move || rank().is_some()>
                <a id="profile-rank" class="vk-profile-rank"
                    href=crate::discovery::ExploreMode::RANKING_HREF
                    aria-label=move || rank().map(|n| format!("Hạng {n} trên bảng Đánh giá cao"))>
                    <strong class="vk-profile-metric__number vk-profile-rank__number tabular-nums">{move || rank().map(|n| format!("#{n}"))}</strong>
                    <span class="vk-profile-metric__label vk-profile-rank__label">
                        "Hạng"<Icon name=IconName::ExpandMore size=IconSize::Small />
                    </span>
                </a>
            </Show>
        </Show>
    }
}
