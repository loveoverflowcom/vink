//! Head fields belong to the lifetime of the public projection that rendered the page.
use leptos::prelude::*;
use leptos_meta::{Link, Meta, Script};
use serde_json::Value;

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
