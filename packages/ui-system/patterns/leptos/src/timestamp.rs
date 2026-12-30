//! Deterministic UTC for SSR and first hydration, with device-local display after mount.
use leptos::prelude::*;
use time::OffsetDateTime;
#[cfg(target_arch = "wasm32")]
use time::UtcOffset;
use vink_intl::{
    Deed, INVALID, absolute, absolute_dot, calendar_date, exact_utc_label, social,
    timestamp_millis, utc_instant, utc_label,
};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum TimeMode {
    #[default]
    Social,
    Date,
    Absolute,
    CompactDot,
    /// `14:12 hôm nay`; a day further away than yesterday or tomorrow is written out.
    Day,
    /// `14:12`, for a row under a heading that already names the day ([`day_heading`]).
    Clock,
    /// [`Social`](Self::Social) led by what happened: `Sửa hôm qua`, `Tạo 22/12`. The UTC
    /// fallback says it too: `Sửa lúc …`.
    Deed(Deed),
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(inline_js = "
let cachedZone, exactFormat;
export function viewerZone() {
    return new Intl.DateTimeFormat('vi-VN').resolvedOptions().timeZone;
}
// getTimezoneOffset rounds historical second offsets to minutes. Interpret the actual
// local civil fields as UTC to recover the complete offset. setUTCFullYear also keeps years 1–99.
export function viewerOffset(ms) {
    const local = new Date(ms), civil = new Date(0);
    civil.setUTCFullYear(local.getFullYear(), local.getMonth(), local.getDate());
    civil.setUTCHours(local.getHours(), local.getMinutes(), local.getSeconds(), local.getMilliseconds());
    return (civil.getTime() - ms) / 1000;
}
export function viewerExact(ms, zone) {
    if (cachedZone !== zone || !exactFormat) {
        exactFormat = new Intl.DateTimeFormat('vi-VN', {
            timeZone:zone, year:'numeric', month:'2-digit', day:'2-digit',
            hour:'2-digit', minute:'2-digit', second:'2-digit', hourCycle:'h23', timeZoneName:'longOffset'
        });
        cachedZone = zone;
    }
    return exactFormat.format(ms) + ' (' + zone + ')';
}
")]
extern "C" {
    #[wasm_bindgen::prelude::wasm_bindgen(catch, js_name = viewerZone)]
    fn viewer_zone() -> Result<String, wasm_bindgen::JsValue>;
    #[wasm_bindgen::prelude::wasm_bindgen(js_name = viewerOffset)]
    fn viewer_offset(ms: f64) -> i32;
    #[wasm_bindgen::prelude::wasm_bindgen(catch, js_name = viewerExact)]
    fn viewer_exact(ms: f64, zone: &str) -> Result<String, wasm_bindgen::JsValue>;
}

#[derive(Clone, Copy)]
struct DisplayClock {
    now: RwSignal<Option<i64>>,
    zone: RwSignal<Option<String>>,
    day: Memo<Option<time::Date>>,
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> i64 {
    leptos::web_sys::js_sys::Date::now() as i64
}

impl DisplayClock {
    fn social_label(self, at: OffsetDateTime, deed: Option<Deed>) -> Option<String> {
        let say = |now, today| match deed {
            Some(deed) => deed.social(at, now, today),
            None => social(at, now, today),
        };
        let now = self.now.get()?;
        // A new row can arrive between minute ticks. Recheck the device clock
        // before treating a just-saved work as a future event.
        #[cfg(target_arch = "wasm32")]
        if at.unix_timestamp_nanos() > i128::from(now) * 1_000_000 {
            let current = now_ms();
            return Some(say(current, local_instant(current)?.date()));
        }
        Some(say(now, self.day.get()?))
    }
}

fn local_instant(ms: i64) -> Option<OffsetDateTime> {
    #[cfg(target_arch = "wasm32")]
    {
        let utc = OffsetDateTime::from_unix_timestamp_nanos(i128::from(ms) * 1_000_000).ok()?;
        utc.checked_to_offset(UtcOffset::from_whole_seconds(viewer_offset(ms as f64)).ok()?)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = ms;
        None
    }
}

/// An RFC 3339 instant as a local 24-hour time, when a viewer timezone is available.
pub fn viewer_clock_time(instant: &str) -> Option<String> {
    let local = local_instant(timestamp_millis(instant)?)?;
    Some(format!("{:02}:{:02}", local.hour(), local.minute()))
}

/// An RFC 3339 instant as a local `DD/MM/YYYY`, when a viewer timezone is available.
pub fn viewer_calendar_day(instant: &str) -> Option<String> {
    let local = local_instant(timestamp_millis(instant)?)?;
    Some(format!(
        "{:02}/{:02}/{:04}",
        local.day(),
        u8::from(local.month()),
        local.year()
    ))
}

/// Today on the viewer's calendar, when a viewer timezone is available.
pub fn viewer_today() -> Option<time::Date> {
    #[cfg(target_arch = "wasm32")]
    {
        local_instant(now_ms()).map(|now| now.date())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        None
    }
}

/// The start of a civil day with the viewer's local offset. If a zone skipped a whole day,
/// the next day's start is still the correct exclusive end of the preceding day. Callers
/// validating an entered date can detect that jump by comparing the returned local date.
pub fn viewer_day_start(day: time::Date) -> Option<OffsetDateTime> {
    #[cfg(target_arch = "wasm32")]
    {
        // setFullYear leaves years 0–99 intact, unlike the multi-argument constructor.
        let midnight = leptos::web_sys::js_sys::Date::new_with_year_month_day(2000, 0, 1);
        let at = midnight.set_full_year_with_month_date(
            u32::try_from(day.year()).ok()?,
            i32::from(u8::from(day.month())) - 1,
            i32::from(day.day()),
        );
        local_instant(at as i64)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = day;
        None
    }
}

/// Install once at the Web root. SSR and the initial hydration pass have no viewer zone.
pub fn provide_display_clock(visible: Signal<bool>) {
    let now = RwSignal::new(None::<i64>);
    let zone = RwSignal::new(None::<String>);
    let day = Memo::new(move |_| {
        zone.with(|zone| {
            zone.as_ref()
                .and_then(|_| local_instant(now.get()?))
                .map(|d| d.date())
        })
    });
    provide_context(DisplayClock { now, zone, day });
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if visible.get() {
            let tick = move || now.set(Some(now_ms()));
            zone.set(viewer_zone().ok());
            tick();
            if let Ok(handle) = set_interval_with_handle(tick, std::time::Duration::from_secs(60)) {
                on_cleanup(move || handle.clear());
            }
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    let _ = visible;
}

fn near_day(at: OffsetDateTime, today: time::Date) -> String {
    let day = match (at.date() - today).whole_days() {
        0 => "hôm nay",
        -1 => "hôm qua",
        1 => "ngày mai",
        _ => return absolute(at),
    };
    format!("{:02}:{:02} {day}", at.hour(), at.minute())
}

fn day_group(day: time::Date, today: time::Date) -> &'static str {
    match (today - day).whole_days() {
        0 => "Hôm nay",
        1..=6 => "7 ngày qua",
        n if n < 0 => "Sắp tới",
        _ => "Cũ hơn",
    }
}

/// Track only a change of local day or zone, independent of inbox data and row identities.
pub fn inbox_day_group() -> impl Fn(&str) -> &'static str + Copy {
    let clock = use_context::<DisplayClock>();
    move |timestamp| {
        let Some(ms) = timestamp_millis(timestamp) else {
            return "Chưa rõ thời gian";
        };
        let Some(clock) = clock else {
            return "Thông báo";
        };
        clock.zone.track();
        let Some((today, instant)) = clock.day.get().zip(local_instant(ms)) else {
            return "Thông báo";
        };
        day_group(instant.date(), today)
    }
}

fn day_name(day: time::Date, today: Option<time::Date>) -> String {
    match today.map(|today| (day - today).whole_days()) {
        Some(0) => "Hôm nay".into(),
        Some(-1) => "Hôm qua".into(),
        _ => format!(
            "{:02}/{:02}/{:04}",
            day.day(),
            u8::from(day.month()),
            day.year()
        ),
    }
}

/// Names the viewer's civil day of an instant: `Hôm nay`, `Hôm qua`, `24/12/2026`. Tracks only a
/// change of local day or zone. Without a viewer zone the day is the UTC one and says so.
pub fn day_heading() -> impl Fn(&str) -> String + Copy {
    let clock = use_context::<DisplayClock>();
    move |timestamp| {
        let Some(at) = utc_instant(timestamp) else {
            return "Chưa rõ thời gian".into();
        };
        let local = clock.and_then(|clock| {
            clock.zone.track();
            let today = clock.day.get()?;
            Some((local_instant(timestamp_millis(timestamp)?)?.date(), today))
        });
        match local {
            Some((day, today)) => day_name(day, Some(today)),
            None => format!("{} (UTC)", day_name(at.date(), None)),
        }
    }
}

#[derive(Clone, PartialEq)]
struct LocalTime {
    at: OffsetDateTime,
    exact: String,
}

#[component]
pub fn Timestamp(
    instant: String,
    #[prop(optional)] mode: TimeMode,
    #[prop(optional)] disclosure: bool,
    #[prop(optional)] class: &'static str,
    #[prop(optional)] description_id: String,
    #[prop(optional)] context: &'static str,
) -> impl IntoView {
    let Some(at) = utc_instant(&instant) else {
        return view! { <span class=class id=(!description_id.is_empty()).then_some(description_id)>{INVALID}</span> }.into_any();
    };
    let deed = match mode {
        TimeMode::Deed(deed) => Some(deed),
        _ => None,
    };
    let fallback = match deed {
        Some(deed) => deed.at(&utc_label(at)),
        None => utc_label(at),
    };
    let exact_utc = exact_utc_label(at);
    let clock = use_context::<DisplayClock>();
    let local = Memo::new(move |_| {
        #[cfg(target_arch = "wasm32")]
        {
            let ms = at.unix_timestamp_nanos().div_euclid(1_000_000) as i64;
            let zone = clock?.zone.get()?;
            Some(LocalTime {
                at: at.checked_to_offset(local_instant(ms)?.offset())?,
                exact: viewer_exact(ms as f64, &zone).ok()?,
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            None::<LocalTime>
        }
    });
    let exact = Memo::new(move |_| {
        local.with(|value| {
            value
                .as_ref()
                .map_or_else(|| exact_utc.clone(), |v| v.exact.clone())
        })
    });
    let expanded = disclosure.then(|| RwSignal::new(false));
    let label = Memo::new(move |_| {
        if expanded.is_some_and(|expanded| expanded.get()) {
            return exact.get();
        }
        local.with(|value| {
            let (Some(value), Some(clock)) = (value, clock) else {
                return fallback.clone();
            };
            match mode {
                TimeMode::Social | TimeMode::Deed(_) => clock
                    .social_label(value.at, deed)
                    .unwrap_or_else(|| fallback.clone()),
                TimeMode::Absolute => absolute(value.at),
                TimeMode::CompactDot => absolute_dot(value.at),
                TimeMode::Date => calendar_date(value.at),
                TimeMode::Clock => format!("{:02}:{:02}", value.at.hour(), value.at.minute()),
                TimeMode::Day => clock
                    .day
                    .get()
                    .map_or_else(|| absolute(value.at), |today| near_day(value.at, today)),
            }
        })
    });
    let description = Memo::new(move |_| {
        if context.is_empty() {
            exact.get()
        } else {
            format!("{context}: {}", exact.get())
        }
    });
    let time = view! {
        <time class=class datetime=instant title=move || exact.get() aria-description=move || description.get()>
            {move || label.get()}
        </time>
    };
    if let Some(expanded) = expanded {
        view! { <button type="button" class="vk-time-disclosure" aria-pressed=move || expanded.get().to_string()
            aria-label=move || format!("Thời điểm chính xác: {}", exact.get())
            on:click=move |_| expanded.update(|value| *value = !*value)
            on:keydown=move |e| if e.key() == "Escape" && expanded.get_untracked() { e.stop_propagation(); expanded.set(false) }>
            {time}
        </button> }.into_any()
    } else {
        view! { {time} {(!description_id.is_empty()).then(|| view! { <span hidden id=description_id>{move || description.get()}</span> })} }.into_any()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_near_day_is_named_by_its_civil_date() {
        let at =
            |s| OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339).unwrap();
        let today = at("2026-12-26T09:00:00+07:00").date();
        for (instant, label) in [
            ("2026-12-26T00:05:00+07:00", "00:05 hôm nay"),
            ("2026-12-25T23:59:00+07:00", "23:59 hôm qua"),
            ("2026-12-27T06:12:00+07:00", "06:12 ngày mai"),
            ("2026-12-24T16:20:00+07:00", "16:20, 24/12/2026"),
        ] {
            assert_eq!(near_day(at(instant), today), label);
        }
    }

    #[test]
    fn a_day_heading_names_only_today_and_yesterday() {
        let day = |d| time::Date::from_calendar_date(2027, time::Month::January, d).unwrap();
        let today = Some(day(2));
        assert_eq!(day_name(day(2), today), "Hôm nay");
        assert_eq!(day_name(day(1), today), "Hôm qua");
        assert_eq!(day_name(day(3), today), "03/01/2027");
        assert_eq!(day_name(day(2), None), "02/01/2027");
        let heading = Owner::new().with(day_heading);
        assert_eq!(heading("2026-12-31T23:30:00Z"), "31/12/2026 (UTC)");
        assert_eq!(heading("2026-02-30T08:30:00Z"), "Chưa rõ thời gian");
    }

    #[test]
    fn inbox_groups_by_civil_day_across_dst() {
        let date = |s| {
            OffsetDateTime::parse(s, &time::format_description::well_known::Rfc3339)
                .unwrap()
                .date()
        };
        assert_eq!(
            day_group(
                date("2026-03-08T00:02:00-08:00"),
                date("2026-03-09T00:01:00-07:00")
            ),
            "7 ngày qua"
        );
    }

    #[test]
    fn ssr_keeps_instant_and_explicit_zone_in_all_time_consumers() {
        let html = Owner::new().with(|| {
            view! {
                <Timestamp instant="2026-11-02T00:30:00+07:00".into() />
            }
            .to_html()
        });
        assert!(
            html.contains("datetime=\"2026-11-02T00:30:00+07:00\""),
            "{html}"
        );
        assert!(html.contains("01/11/2026, 17:30 UTC"), "{html}");
    }

    #[test]
    fn ssr_leads_a_deed_with_its_verb_and_leaves_an_invalid_instant_alone() {
        let render = |instant: &str| {
            let instant = instant.to_owned();
            Owner::new().with(|| {
                view! { <Timestamp instant mode=TimeMode::Deed(Deed::Created) /> }.to_html()
            })
        };
        let html = render("2026-11-02T00:30:00+07:00");
        assert!(
            html.contains("datetime=\"2026-11-02T00:30:00+07:00\"")
                && html.contains("Tạo lúc 01/11/2026, 17:30 UTC")
                && html.contains("title=\"17:30:00 UTC, 01/11/2026\""),
            "{html}"
        );
        let invalid = render("2026-02-30T08:30:00Z");
        assert!(
            invalid.contains(INVALID) && !invalid.contains("Tạo"),
            "{invalid}"
        );
    }
}
