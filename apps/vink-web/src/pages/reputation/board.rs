use crate::contract::reputation::{Fault, Row};
use leptos::prelude::*;
use vink_patterns::{Author, AuthorIdentity, ProfileLink};
use vink_ui::{AvatarSize, Button, ButtonVariant, IndicatorSize, LoadingIndicator};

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

    view! {
        <section class="vk-rep-board" data-growth=growth.then_some("true") aria-label="Xếp hạng tác giả">
            <Show when=move || !rows.with(Vec::is_empty)>
                <div class="vk-rep-board__header" aria-hidden="true">
                    <span class="vk-rep-board__header-score">"Ấn"</span>
                    {growth.then(|| view! { <span class="vk-rep-board__header-growth">"Tăng trưởng"</span> })}
                </div>
            </Show>
            <ol class="vk-rep-board__list" role="list" aria-label="Thứ hạng">
                <For each=move || rows.get().into_iter().enumerate()
                    key=|(_, row)| (row.handle.clone(), row.avatar.clone()) children=|(i, row)| {
                        let author = Author {
                            image: row.avatar.map_or_else(Default::default, |avatar| avatar.image(false)),
                            name: row.pen_name, key: Some(row.handle.clone()),
                            profile: Some(ProfileLink { href: format!("/@{}",row.handle), handle: row.handle }),
                            published_at: String::new(), neutral: false, is_moderator: false,
                        };
                        view! {
                            <li class="vk-rep-board__row">
                                <span class="vk-rep-board__rank"><span class="vk-ui-visually-hidden">"Hạng "</span>{i + 1}</span>
                                <AuthorIdentity author size=AvatarSize::Medium />
                                <dl class="vk-rep-board__values">
                                    <div><dt>"Ấn"</dt><dd>{vink_intl::format_vi_count(row.score)}</dd></div>
                                    {row.growth_tenths.map(|g| view! { <div><dt>"Tăng trưởng"</dt>
                                        <dd class="vk-rep-growth">{growth_label(g)}</dd></div> })}
                                </dl>
                            </li>
                        }
                    } />
            </ol>
            <div class="vk-rep-board__state" data-footer=move || rows.with(|r| !r.is_empty()).then_some("true")>
                {move || match status.get() {
                    Status::Loading => {
                        let label = if rows.with(Vec::is_empty) {
                            "Đang tải bảng xếp hạng"
                        } else {
                            "Đang tải thêm tác giả"
                        };
                        view! { <LoadingIndicator size=IndicatorSize::Medium label /> }.into_any()
                    }
                    Status::Failed(Fault::Disabled | Fault::Hidden) => view! { <p role="status">"Xếp hạng chưa mở."</p> }.into_any(),
                    Status::Failed(fault) => {
                        let message = match fault {
                            Fault::Incomplete => "Bảng kỳ này chưa đầy đủ.",
                            Fault::Network if more.get() => "Chưa tải thêm được tác giả.",
                            _ => "Bảng xếp hạng tạm chưa sẵn sàng.",
                        };
                        view! { <p role="status">{message}</p>
                            <Button variant=ButtonVariant::Tonal on_press=move |_| retry.run(())>"Thử lại"</Button> }.into_any()
                    }
                    Status::Ready if !more.get() => view! { <p role="status">{if rows.with(Vec::is_empty) {
                        "Chưa có tác giả trong bảng hiện hành."
                    } else { "Đã hết bảng xếp hạng." }}</p> }.into_any(),
                    _ => ().into_any(),
                }}
            </div>
            <div node_ref=sentinel aria-hidden="true" class="vk-rep-sentinel"></div>
        </section>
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
    use crate::read_lifecycle::{Intent, PageChain, ReadOwner};
    use wasm_bindgen::{JsCast, closure::Closure};

    let owner = StoredValue::new(ReadOwner::new((metric, calendar)));
    let chain = StoredValue::new(PageChain::default());
    let snapshot = StoredValue::new(String::new());
    let expiry = RwSignal::new(None::<i64>);
    let flight = RwSignal::new(None);
    let request = move |intent: Intent| {
        let cursor = (intent == Intent::Append)
            .then(|| chain.with_value(|p| p.next_cursor.clone()))
            .flatten();
        let Some(ticket) = owner
            .try_update_value(|owner| owner.begin(intent, cursor))
            .flatten()
        else {
            return;
        };
        if intent != Intent::Append {
            rows.set(Vec::new());
            chain.set_value(PageChain::default());
            more.set(false);
            expiry.set(None);
        }
        status.set(Status::Loading);
        flight.set(Some(ticket));
    };
    let restart = move || request(Intent::Restart);
    request(Intent::Initial);
    crate::read_events::observe(move || {
        if crate::read_events::visible() {
            restart();
        }
    });
    Effect::new(move |_| {
        let Some(ticket) = flight.get() else { return };
        let mut path = format!("/api/v1/reputation/boards/{metric}/{calendar}?limit=20");
        if let Some(cursor) = &ticket.cursor {
            path.push_str("&cursor=");
            path.push_str(&crate::discovery::encode(cursor));
        }
        leptos::task::spawn_local_scoped_with_cancellation(async move {
            let result = crate::api::reputation_get::<Page>(&path).await;
            if !owner
                .try_update_value(|o| o.finish(&ticket))
                .unwrap_or(false)
            {
                return;
            }
            let append = ticket.intent == Intent::Append;
            let result = result.and_then(|page| {
                let ends_at =
                    vink_intl::timestamp_millis(&page.period_ends_at).ok_or(Fault::Unavailable)?;
                if page.board != metric
                    || page.calendar != calendar
                    || page.snapshot.is_empty()
                    || page.entries.len() > 20
                    || rows.with_untracked(Vec::len) + page.entries.len() > 100
                    || page.entries.iter().any(|r| {
                        (metric == "growth") != r.growth_tenths.is_some()
                            || r.growth_tenths.is_some_and(|g| g < 0)
                    })
                {
                    return Err(Fault::Unavailable);
                }
                if append && !snapshot.with_value(|s| s == &page.snapshot) {
                    return Err(Fault::Stale);
                }
                if chain.try_update_value(|c| {
                    c.accept(
                        &ticket,
                        page.entries.iter().map(|r| r.handle.clone()),
                        page.next_cursor.clone(),
                    )
                }) != Some(true)
                {
                    return Err(Fault::Unavailable);
                }
                snapshot.set_value(page.snapshot);
                rows.update(|r| r.extend(page.entries));
                more.set(page.next_cursor.is_some() && rows.with_untracked(Vec::len) < 100);
                expiry.set(Some(ends_at));
                Ok(())
            });
            match result {
                Ok(()) => status.set(Status::Ready),
                Err(Fault::Stale) if append => restart(),
                Err(error) => {
                    // Only a transport failure leaves an otherwise qualified page available for retry.
                    if error != Fault::Network || !append {
                        rows.set(Vec::new());
                        more.set(false);
                        chain.set_value(PageChain::default());
                    }
                    status.set(Status::Failed(error));
                }
            }
        });
    });
    Effect::new(move |_| {
        if let Some(end) = expiry.get() {
            let delay = (end as f64 - js_sys::Date::now()).clamp(1000.0, i32::MAX as f64);
            if let Ok(timer) =
                set_timeout_with_handle(restart, std::time::Duration::from_millis(delay as u64))
            {
                on_cleanup(move || timer.clear());
            }
        }
    });
    Effect::new(move |_| {
        if status.get() != Status::Ready || !more.get() {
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
        assert_eq!(html.matches("role=\"progressbar\"").count(), 1);
        assert!(html.contains("Đang tải bảng xếp hạng"), "{html}");
        assert!(!html.contains("vk-ui-arc--sm"), "{html}");
    }
}
