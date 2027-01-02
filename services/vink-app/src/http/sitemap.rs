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
use vink_public_url::{Page, encode_segment};

const XML: &str = "application/xml; charset=utf-8";
const NS: &str = "http://www.sitemaps.org/schemas/sitemap/0.9";
const MAX_URLS: usize = 50_000;
const SECTIONS: [(SitemapSection, &str); 5] = [
    (Works, "/sitemap-works.xml"),
    (Profiles, "/sitemap-profiles.xml"),
    (Tags, "/sitemap-tags.xml"),
    (Sketches, "/sitemap-sketches.xml"),
    (Collections, "/sitemap-collections.xml"),
];

pub(super) fn routes() -> Router<AppState> {
    let mut router = Router::new()
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(index));
    for (section, path) in SECTIONS {
        router = router.route(path, get(move |State(state)| page(state, section)));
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
    for (section, path) in SECTIONS {
        if !matches!(section, Works | Sketches) {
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

async fn page(state: AppState, section: SitemapSection) -> Response {
    let origin = xml_origin(&state);
    let home = matches!(section, Works);
    let sketches = matches!(section, Sketches);
    let capacity = MAX_URLS - usize::from(home || sketches);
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
    if sketches {
        writeln!(xml, "<url><loc>{origin}/sketches</loc></url>").unwrap();
    }
    if !home && !sketches && keys.is_empty() {
        return (StatusCode::NOT_FOUND, [(header::CACHE_CONTROL, "no-store")]).into_response();
    }
    if keys.len() > capacity {
        tracing::error!("sitemap section needs subdivision");
        return unavailable();
    }
    for (id, label) in keys {
        let path = match section {
            Works => Page::Work.href(&id, Some(&label)),
            Sketches => vink_public_url::sketch_href(&id, &label),
            Collections => Page::Collection.href(&id, Some(&label)),
            Tags => Page::Tag.href(&id, Some(&label)),
            Profiles => format!("/@{}", encode_segment(&id)),
        };
        writeln!(xml, "<url><loc>{origin}{path}</loc></url>").unwrap();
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
