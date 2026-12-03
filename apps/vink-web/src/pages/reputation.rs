use crate::contract::reputation::{Fault, Score};
use leptos::prelude::*;
use vink_ui::{
    Button, ButtonVariant, ExpressiveShape, IconName, LoadingIndicator, ShapeMark,
    TooltipIconButton,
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
                    answer.set(Some(result));
                }
            });
        });
    }
    #[cfg(not(feature = "browser"))]
    let _ = handle;

    view! {
        <Show when=move || !matches!(answer.get(), Some(Err(Fault::Disabled | Fault::Hidden)))>
            <section id="profile-an" class="vk-rep-score" aria-labelledby="profile-score-heading">
                <ShapeMark shape=ExpressiveShape::Cookie icon=IconName::PenFlight glyph=true />
                <div class="vk-rep-score__content">
                    <ProfileAnHeading />
                    {move || match answer.get() {
                        None => view! { <LoadingIndicator label="Đang tải Ấn" /> }.into_any(),
                        Some(Ok(score)) => view! {
                            <strong class="vk-rep-score__value">{vink_intl::format_vi_count(score.score)}</strong>
                        }.into_any(),
                        Some(Err(_)) => view! {
                            <p role="status">"Chưa tải được Ấn lúc này."</p>
                            <Button variant=ButtonVariant::Tonal on_press=move |_| {
                                super::focus_recovery("profile-score-heading");
                                retry();
                            }>"Thử lại"</Button>
                        }.into_any(),
                    }}
                </div>
                <a class="vk-rep-score__ranking" href=crate::discovery::ExploreMode::RANKING_HREF>"Xếp hạng"</a>
            </section>
        </Show>
    }
}

#[component]
fn ProfileAnHeading() -> impl IntoView {
    view! {
        <div class="vk-rep-score__heading">
            <h2 id="profile-score-heading" tabindex="-1">"Ấn"</h2>
            <TooltipIconButton id="profile-an-help" icon=IconName::Info
                label="Giới thiệu về Ấn"
                tooltip="Ấn từ Thấm và Ưng. Mốc đầu: 1.000."
                touch_disclosure=true compact=true prefer_above=true fallback_dialog=true />
        </div>
    }
    .into_any()
}
