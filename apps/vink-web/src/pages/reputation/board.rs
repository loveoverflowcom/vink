#[cfg(any(feature = "browser", test))]
mod state;
use crate::contract::reputation::{Fault, Row};
use crate::ui::empty_state::{EmptyArtwork, EmptyState};
use leptos::prelude::*;
use vink_patterns::{Author, AuthorIdentity, ProfileLink};
use vink_ui::{AvatarSize, Button, ButtonVariant, LoadingSize, LoadingView};

pub(crate) fn ranking_summary(metric: &str, calendar: &str) -> &'static str {
    match (metric, calendar) {
        ("growth", "month") => "Xếp hạng · Đang lên · Tháng này",
        ("growth", _) => "Xếp hạng · Đang lên · Tuần này",
        _ => "Xếp hạng · Đánh giá cao",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(feature = "browser"),
    allow(
        dead_code,
        reason = "SSR renders the pending board before the browser read"
    )
)]
enum Status {
    Loading,
    Ready,
    Failed(Fault),
}

#[component]
pub(crate) fn RankingBoard(metric: &'static str, calendar: &'static str) -> impl IntoView {
    let growth = metric == "growth";
    let month = calendar == "month";
    let rows = RwSignal::new(Vec::<Row>::new());
    let status = RwSignal::new(Status::Loading);
    let more = RwSignal::new(false);
    let sentinel = NodeRef::<leptos::html::Div>::new();
    #[cfg(feature = "browser")]
    let retry = load(metric, calendar, rows, status, more, sentinel);
    #[cfg(not(feature = "browser"))]
    let retry = {
        let _ = (metric, calendar);
        Callback::new(|()| {})
    };
    let initial = Memo::new(move |_| status.get() == Status::Loading && rows.with(Vec::is_empty));

    view! {
        <section class="vk-rep-board" data-growth=growth.then_some("true") aria-label="Xếp hạng tác giả">
            <Show when=move || !rows.with(Vec::is_empty)>
                <div data-nosnippet="" class="vk-rep-board__header" aria-hidden="true">
                    <span class="vk-rep-board__header-score">"Ấn"</span>
                    {growth.then(|| view! { <span class="vk-rep-board__header-growth">"Tăng trưởng"</span> })}
                </div>
            </Show>
            <ol class="vk-rep-board__list" role="list" aria-label="Thứ hạng">
                <For each=move || rows.get().into_iter().enumerate()
                    key=|(i, row)| (*i, row.handle.clone(), row.pen_name.clone(), row.avatar.clone(), row.score, row.growth_tenths) children=|(i, row)| {
                        let author = Author {
                            image: row.avatar.map_or_else(Default::default, |avatar| avatar.image(false)),
                            name: row.pen_name, key: Some(row.handle.clone()),
                            profile: Some(ProfileLink { href: format!("/@{}",row.handle), handle: row.handle }),
                            published_at: String::new(), neutral: false, is_moderator: false,
                        };
                        view! {
                            <li class="vk-rep-board__row">
                                <span data-nosnippet="" class="vk-rep-board__rank"><span class="vk-ui-visually-hidden">"Hạng "</span>{i + 1}</span>
                                <AuthorIdentity author size=AvatarSize::Medium />
                                <dl class="vk-rep-board__values">
                                    <div data-nosnippet=""><dt>"Ấn"</dt><dd>{vink_intl::format_vi_count(row.score)}</dd></div>
                                    {row.growth_tenths.map(|g| view! { <div data-nosnippet=""><dt>"Tăng trưởng"</dt>
                                        <dd class="vk-rep-growth">{growth_label(g)}</dd></div> })}
                                </dl>
                            </li>
                        }
                    } />
            </ol>
            <Show when=move || initial.get()>
                <crate::ui::PendingList label="Đang tải bảng xếp hạng" shape=vink_ui::SkeletonShape::Ranked pending=initial />
            </Show>
            <div data-nosnippet="" class="vk-rep-board__state" data-footer=move || rows.with(|r| !r.is_empty()).then_some("true")>
                {move || match status.get() {
                    Status::Loading if initial.get() => ().into_any(),
                    Status::Loading => view! {
                        <LoadingView size=LoadingSize::Lg label="Đang tải thêm tác giả" />
                    }.into_any(),
                    Status::Failed(Fault::Disabled | Fault::Hidden) => view! { <p role="status">"Xếp hạng chưa mở."</p> }.into_any(),
                    Status::Failed(Fault::Incomplete) => view! {
                        <IncompleteRanking growth month />
                    }.into_any(),
                    Status::Failed(fault) => {
                        let message = match fault {
                            Fault::Network if more.get() => "Chưa tải thêm được tác giả.",
                            _ => "Bảng xếp hạng tạm chưa sẵn sàng.",
                        };
                        view! { <p role="status">{message}</p>
                            <Button variant=ButtonVariant::Tonal on_press=move |_| retry.run(())>"Thử lại"</Button> }.into_any()
                    }
                    Status::Ready if rows.with(Vec::is_empty) && !more.get() => view! {
                        <EmptyState region=true artwork=EmptyArtwork::Ranking announce=true
                            message="Chưa có tác giả trong bảng hiện hành." />
                    }.into_any(),
                    _ => ().into_any(),
                }}
            </div>
            <div node_ref=sentinel aria-hidden="true" class="vk-rep-sentinel"></div>
        </section>
    }
}

#[component]
fn IncompleteRanking(growth: bool, month: bool) -> impl IntoView {
    let title = if month {
        "Chưa đủ dữ liệu để xếp hạng tháng này"
    } else {
        "Chưa đủ dữ liệu để xếp hạng tuần này"
    };
    let hint = match (growth, month) {
        (true, true) => "Bạn có thể chọn “Tuần này” để xem kỳ khác.",
        (true, false) => "Bạn có thể chọn “Tháng này” để xem kỳ khác.",
        (false, _) => "Bảng Đánh giá cao cần dữ liệu của cả kỳ.",
    };
    view! {
        <div class="vk-ranking-incomplete" role="status">
            <svg width="134" height="94" viewBox="0 0 134 94" aria-hidden="true" data-illustration="ranking-calendar">
                <path fill="currentColor" opacity=".12" d="M8 57C6 35 33 8 58 14c26 5 59-12 68 25 10 38-35 47-60 48S11 80 8 57"/>
                <g transform="rotate(-7 65 45)" stroke="currentColor" stroke-linecap="round" fill="none">
                    <rect x="31" y="16" width="71" height="62" rx="11" stroke-width="2.5"/>
                    <path d="M32 34h69" stroke-width="2"/>
                    <path d="M47 10v13M86 10v13" stroke-width="5"/>
                    <path d="M48 64V56m13 8V48m13 16v-9" stroke-width="7" opacity=".7"/>
                </g>
                <circle cx="99" cy="68" r="16" fill="currentColor"/>
                <path d="M99 67v8m0-14v.4" stroke="var(--vk-on-primary)" stroke-linecap="round" stroke-width="3"/>
            </svg>
            <h3>{title}</h3>
            <p>{hint}</p>
        </div>
    }
}

fn growth_label(tenths: i64) -> String {
    format!(
        "+{},{}",
        vink_intl::format_vi_count(tenths / 10),
        tenths % 10
    )
}

#[cfg(feature = "browser")]
fn load(
    metric: &'static str,
    calendar: &'static str,
    rows: RwSignal<Vec<Row>>,
    status: RwSignal<Status>,
    more: RwSignal<bool>,
    sentinel: NodeRef<leptos::html::Div>,
) -> Callback<()> {
    use crate::contract::reputation::Page;
    use crate::read_events::{Hint, now, observe_lifecycle, visible};
    use crate::read_lifecycle::Intent;
    use wasm_bindgen::{JsCast, closure::Closure};

    let wall = || js_sys::Date::now() as i64;
    let state = StoredValue::new(state::BoardState::new((metric, calendar)));
    on_cleanup(move || state.update_value(|s| s.owner.dispose()));
    let flight = RwSignal::new(None);
    let request = move |intent: Intent| {
        if let Some(ticket) = state.try_update_value(|s| s.begin(intent)).flatten() {
            if intent != Intent::Refresh {
                status.set(Status::Loading);
            }
            flight.set(Some(ticket));
        }
    };
    request(Intent::Initial);
    let schedule = Trigger::new();
    let wake = move |restored| {
        schedule.notify();
        if state.try_update_value(|s| s.hint(restored, visible(), now(), wall())) == Some(true) {
            request(Intent::Refresh);
        }
    };
    observe_lifecycle(move |hint| wake(hint == Hint::HistoryRestored));
    Effect::new(move |_| {
        let Some(ticket) = flight.get() else { return };
        let mut path = format!("/api/v1/reputation/boards/{metric}/{calendar}?limit=20");
        if let Some(cursor) = &ticket.cursor {
            path.push_str("&cursor=");
            path.push_str(&crate::discovery::encode(cursor));
        }
        leptos::task::spawn_local_scoped_with_cancellation(async move {
            let result = crate::api::reputation_get::<Page>(&path).await;
            state.try_update_value(|s| {
                rows.try_maybe_update(|list| (s.finish(&ticket, result, list, now(), wall()), ()));
                if more.get_untracked() != s.more {
                    more.set(s.more);
                }
                if status.get_untracked() != s.status {
                    status.set(s.status);
                }
                flight.set(None);
            });
        });
    });
    // Re-arm both expiry and the sentinel after every flight, including a no-op refresh.
    Effect::new(move |_| {
        schedule.track();
        if flight.with(Option::is_some) || !visible() {
            return;
        }
        let Some(delay) = state.with_value(|s| s.delay(now(), wall())) else {
            return;
        };
        let timeout = std::time::Duration::from_millis(delay.ceil().min(i32::MAX as f64) as u64);
        if let Ok(timer) = set_timeout_with_handle(move || wake(false), timeout) {
            on_cleanup(move || timer.clear());
        }
    });
    Effect::new(move |_| {
        if flight.with(Option::is_some) || status.get() != Status::Ready || !more.get() {
            return;
        }
        let Some(node) = sentinel.get() else { return };
        let callback = Closure::<dyn FnMut(js_sys::Array)>::new(move |entries: js_sys::Array| {
            if entries.iter().any(|entry| {
                entry
                    .unchecked_into::<web_sys::IntersectionObserverEntry>()
                    .is_intersecting()
            }) && status.try_get_untracked() == Some(Status::Ready)
            {
                request(Intent::Append);
            }
        });
        let options = web_sys::IntersectionObserverInit::new();
        options.set_root_margin("0px 0px 240px 0px");
        if let Ok(observer) = web_sys::IntersectionObserver::new_with_options(
            callback.as_ref().unchecked_ref(),
            &options,
        ) {
            observer.observe(&node);
            let cleanup = send_wrapper::SendWrapper::new((observer, callback));
            on_cleanup(move || {
                let (observer, _callback) = cleanup.take();
                observer.disconnect();
            });
        }
    });
    Callback::new(move |()| {
        request(if more.get_untracked() {
            Intent::Append
        } else {
            Intent::Restart
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incomplete_ranking_offers_only_available_periods_without_retry() {
        for (growth, month, period, other) in [
            (true, true, "tháng này", "Tuần này"),
            (true, false, "tuần này", "Tháng này"),
            (false, false, "tuần này", "Đánh giá cao"),
        ] {
            let html = view! { <IncompleteRanking growth month /> }.to_html();
            assert!(html.contains(period) && html.contains(other), "{html}");
            assert!(html.contains("ranking-calendar") && !html.contains("Thử lại"));
            assert_eq!(html.contains("chọn"), growth);
        }
    }

    #[test]
    fn reputation_growth_uses_signed_vietnamese_tenths() {
        assert_eq!(growth_label(152), "+15,2");
        assert_eq!(growth_label(80), "+8,0");
        assert_eq!(growth_label(10005), "+1.000,5");
    }

    #[test]
    fn ranking_summary_and_board_omit_redundant_header_and_row_icons() {
        assert_eq!(ranking_summary("rating", "week"), "Xếp hạng · Đánh giá cao");
        assert_eq!(
            ranking_summary("growth", "week"),
            "Xếp hạng · Đang lên · Tuần này"
        );
        assert_eq!(
            ranking_summary("growth", "month"),
            "Xếp hạng · Đang lên · Tháng này"
        );
        let html = Owner::new()
            .with(|| view! { <RankingBoard metric="growth" calendar="month" /> }.to_html());
        assert!(!html.contains("Hạng · Tác giả"), "{html}");
        assert!(!html.contains("data-icon=\"trending-up\""), "{html}");
        assert!(html.contains("Xếp hạng tác giả"), "{html}");
        assert!(html.contains("vk-rep-board__state"), "{html}");
        assert_eq!(html.matches("role=\"status\"").count(), 1);
        assert!(html.contains("Đang tải bảng xếp hạng"), "{html}");
        assert!(!html.contains("vk-ui-arc"), "{html}");
    }
}
