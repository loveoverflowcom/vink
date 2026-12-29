//! Head fields belong to the lifetime of the public projection that rendered the page.
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Script};
use serde_json::Value;

/// Keep the displayed byline in the title. The API identifies no organization behind a bot.
pub(super) fn work_title(
    work: &mut Value,
    title: &str,
    name: &str,
    neutral: bool,
    bot: bool,
) -> String {
    if neutral || name.trim().is_empty() {
        return format!("{title} — Vink");
    }
    if !bot {
        work["author"] = serde_json::json!({"@type": "Person", "name": name});
    }
    format!("{title} — {name} | Vink")
}

/// A public introduction may be longer than the space available on a share card.
pub(super) fn introduction(text: Option<&str>, fallback: impl FnOnce() -> String) -> String {
    text.map(crate::document::excerpt)
        .filter(|excerpt| !excerpt.is_empty())
        .unwrap_or_else(fallback)
}

#[component]
pub(super) fn PublicHead(
    title: String,
    description: String,
    canonical: String,
    #[prop(default = "website")] kind: &'static str,
) -> impl IntoView {
    let image = crate::canonical_url(&crate::asset_url("/pkg/brand/quote-badge-512.png"));
    view! {
        <Link rel="canonical" href=canonical.clone() />
        <Meta name="description" content=description.clone() />
        <Meta property="og:title" content=title />
        <Meta property="og:type" content=kind />
        <Meta property="og:url" content=canonical />
        <Meta property="og:description" content=description />
        <Meta property="og:site_name" content="Vink" />
        <Meta property="og:image" content=image />
        <Meta name="twitter:card" content="summary" />
    }
}

#[component]
pub(super) fn StructuredData(value: Value) -> impl IntoView {
    // Script raw text is parsed by HTML before JSON. Escaped code points retain
    // their JSON meaning even when a manuscript contains an HTML end tag.
    let json = value
        .to_string()
        .replace('<', "\\u003c")
        .replace('&', "\\u0026")
        .replace('>', "\\u003e");
    // Raw-text children have no hydrated child state in Tachys. Keep the escaped
    // content as an attribute so a revalidated pen name also updates this node.
    view! { <Script type_="application/ld+json" /> }
        .add_any_attr(leptos::tachys::html::element::inner_html(json))
}

#[test]
fn only_a_named_non_bot_gets_a_person_in_reader_metadata() {
    let base = serde_json::json!({"@type":"CreativeWork","name":"Mưa","description":"Trời mưa."});
    for (neutral, bot, name, expected_title) in [
        (false, true, "Gợi Chuyện", "Mưa — Gợi Chuyện | Vink"),
        (true, false, "Tài khoản đã xóa", "Mưa — Vink"),
        (false, false, " ", "Mưa — Vink"),
    ] {
        let mut work = base.clone();
        assert_eq!(
            work_title(&mut work, "Mưa", name, neutral, bot),
            expected_title
        );
        assert_eq!(work, base);
    }
    let mut member = base;
    assert_eq!(
        work_title(&mut member, "Mưa", "An", false, false),
        "Mưa — An | Vink"
    );
    assert_eq!(
        member["author"],
        serde_json::json!({"@type":"Person","name":"An"})
    );
}
