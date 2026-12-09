//! Crawler documents are public reads in both App hosting modes.
use super::AppState;
use crate::persistence::sitemap::SitemapSection::{self, *};
use axum::{
    Router,
    extract::State,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use std::fmt::Write;

const XML: &str = "application/xml; charset=utf-8";
const NS: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";
const MAX_URLS: usize = 50_000;
const SECTIONS: [(SitemapSection, &str, &str); 4] = [
    (Works, "/sitemap-works.xml", "/tac-pham/"),
    (Profiles, "/sitemap-profiles.xml", "/@"),
    (Tags, "/sitemap-tags.xml", "/the/"),
    (Collections, "/sitemap-collections.xml", "/bo-suu-tap/"),
];

pub(super) fn routes() -> Router<AppState> {
    let mut router = Router::new()
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(index));
    for (section, path, prefix) in SECTIONS {
        router = router.route(path, get(move |State(state)| page(state, section, prefix)));
    }
    router
}

fn document(mime: &'static str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, mime),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

async fn robots(State(state): State<AppState>) -> Response {
    document(
        "text/plain; charset=utf-8",
        format!(
            "User-agent: *\nAllow: /\nSitemap: {}/sitemap.xml\n",
            state.public_origin
        ),
    )
}

fn xml_start(root: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<{root} xmlns=\"{NS}\">\n")
}

fn xml_origin(state: &AppState) -> String {
    state
        .public_origin
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

async fn index(State(state): State<AppState>) -> Response {
    let origin = xml_origin(&state);
    let mut xml = xml_start("sitemapindex");
    for (section, path, _) in SECTIONS {
        if !matches!(section, Works) {
            match state.vink.store().sitemap_keys(section, 1).await {
                Ok(keys) if keys.is_empty() => continue,
                Err(_) => return unavailable(),
                Ok(_) => {}
            }
        }
        writeln!(xml, "<sitemap><loc>{origin}{path}</loc></sitemap>").unwrap();
    }
    xml.push_str("</sitemapindex>\n");
    document(XML, xml)
}

async fn page(state: AppState, section: SitemapSection, prefix: &str) -> Response {
    let origin = xml_origin(&state);
    let home = matches!(section, Works);
    let capacity = MAX_URLS - usize::from(home);
    let keys = state
        .vink
        .store()
        .sitemap_keys(section, (capacity + 1) as i64)
        .await;
    let mut xml = xml_start("urlset");
    if home {
        writeln!(xml, "<url><loc>{origin}/</loc></url>").unwrap();
    }
    let Ok(keys) = keys else { return unavailable() };
    if !home && keys.is_empty() {
        return (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, "no-store")]).into_response();
    }
    if keys.len() > capacity {
        tracing::error!(prefix, "sitemap section needs subdivision");
        return unavailable();
    }
    for key in keys {
        // Slugs are canonical Unicode letters/digits separated by hyphens. Encode the
        // URL component before embedding it in XML. UUIDs and handles use ASCII only.
        let segment: String = form_urlencoded::byte_serialize(key.as_bytes()).collect();
        writeln!(xml, "<url><loc>{origin}{prefix}{segment}</loc></url>").unwrap();
    }
    xml.push_str("</urlset>\n");
    document(XML, xml)
}

fn unavailable() -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        [(header::CACHE_CONTROL, "no-store")],
    )
        .into_response()
}
