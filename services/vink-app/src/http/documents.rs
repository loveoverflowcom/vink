//! Resolve public documents before either the static shell or Leptos renders.
//! HEAD on the document itself is the Edge probe. It receives no private principal.
use super::{AppState, contract::TagResolutionView};
use crate::{
    application::catalog::CatalogReadError,
    domain::{follow::FollowDirection, handle, ids::WorkId},
};
use StatusCode as S;
use axum::{
    extract::{Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use uuid::Uuid;
use vink_public_url::{Page, canonical_uuid, encode_segment};

pub(super) fn candidate(path: &str) -> bool {
    let p = path.trim_end_matches('/');
    if p.starts_with("/@") {
        return p.split('/').count() <= 2
            || matches!(
                p.split('/').nth(2),
                Some("followers" | "following" | "nguoi-theo-doi" | "dang-theo-doi")
            );
    }
    matches!(
        p.split('/').nth(1),
        Some("sketches" | "w" | "collections" | "tags" | "bo-suu-tap" | "the")
    ) || (p.starts_with("/tac-pham/") && p.split('/').count() == 3)
}

#[cfg(feature = "legacy-ssr")]
#[derive(Clone)]
pub(super) enum SketchRead {
    List(std::sync::Arc<crate::application::sketches::List>),
    Detail(
        std::sync::Arc<crate::application::sketches::Detail>,
        std::sync::Arc<Vec<crate::application::sketches::Related>>,
    ),
}

struct Document {
    #[cfg(feature = "legacy-ssr")]
    sketch: Option<SketchRead>,
    path: Option<String>,
    index: bool,
    tag: Option<String>,
    status: StatusCode,
}
impl Document {
    fn public(path: String) -> Self {
        Self {
            #[cfg(feature = "legacy-ssr")]
            sketch: None,
            path: Some(path),
            index: true,
            tag: None,
            status: S::OK,
        }
    }
    fn neutral(status: StatusCode) -> Self {
        Self {
            #[cfg(feature = "legacy-ssr")]
            sketch: None,
            path: None,
            index: false,
            tag: None,
            status,
        }
    }
}

fn id(raw: &str) -> Result<Uuid, S> {
    canonical_uuid(raw)
        .and_then(|v| Uuid::parse_str(&v).ok())
        .ok_or(S::NOT_FOUND)
}

async fn resolve(state: &AppState, path: &str, render: bool) -> Result<Document, S> {
    let p = path.trim_end_matches('/');
    let parts: Vec<_> = p[1..].split('/').collect();
    if let [prefix, _, slug] = parts.as_slice()
        && matches!(*prefix, "w" | "collections" | "tags")
        && (slug.len() > vink_public_url::MAX_SLUG_BYTES
            || !slug
                .split('-')
                .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_alphanumeric())))
    {
        return Err(S::NOT_FOUND);
    }
    let store = state.vink.store();
    let unavailable = |_| S::SERVICE_UNAVAILABLE;
    match parts.as_slice() {
        ["sketches"] => {
            let list = state.vink.sketches().await.map_err(unavailable)?;
            #[cfg(feature = "legacy-ssr")]
            if render {
                let mut doc = Document::public("/sketches".into());
                doc.sketch = Some(SketchRead::List(list.into()));
                return Ok(doc);
            }
            drop(list);
            Ok(Document::public("/sketches".into()))
        }
        ["sketches", raw] | ["sketches", raw, _] => {
            let id = id(raw)?;
            if parts
                .get(2)
                .is_some_and(|slug| !vink_public_url::valid_sketch_slug(slug))
            {
                return Err(S::NOT_FOUND);
            }
            #[cfg(feature = "legacy-ssr")]
            if render {
                let Some((detail, others)) =
                    state.vink.sketch_page(id).await.map_err(unavailable)?
                else {
                    return Ok(Document::neutral(S::NOT_FOUND));
                };
                let mut doc = Document::public(vink_public_url::sketch_href(
                    &id.to_string(),
                    &detail.summary.slug,
                ));
                doc.sketch = Some(SketchRead::Detail(detail.into(), others.into()));
                return Ok(doc);
            }
            let _ = render;
            Ok(
                match store.public_sketch_slug(id).await.map_err(unavailable)? {
                    Some(slug) => {
                        Document::public(vink_public_url::sketch_href(&id.to_string(), &slug))
                    }
                    None => Document::neutral(S::NOT_FOUND),
                },
            )
        }
        ["w" | "tac-pham", raw] | ["w", raw, _] => {
            let id = id(raw)?;
            if let Some(title) = store.public_work_title(id).await.map_err(unavailable)? {
                return Ok(Document::public(
                    Page::Work.href(&id.to_string(), Some(&title)),
                ));
            }
            let replacement = store
                .reader_replacement(WorkId::from_uuid(id))
                .await
                .map_err(unavailable)?;
            Ok(Document::neutral(if replacement.is_some() {
                S::OK
            } else {
                S::NOT_FOUND
            }))
        }
        ["collections" | "bo-suu-tap", raw] | ["collections", raw, _] => {
            let id = id(raw)?;
            Ok(
                match store
                    .public_collection_name(id)
                    .await
                    .map_err(unavailable)?
                {
                    Some(name) => {
                        Document::public(Page::Collection.href(&id.to_string(), Some(&name)))
                    }
                    None => Document::neutral(S::NOT_FOUND),
                },
            )
        }
        ["the", raw] | ["tags", raw] | ["tags", raw, _] => {
            let key = if parts[0] == "the" {
                percent_encoding::percent_decode_str(raw)
                    .decode_utf8()
                    .map_err(|_| S::NOT_FOUND)?
                    .into_owned()
            } else {
                store
                    .tag_key(id(raw)?)
                    .await
                    .map_err(unavailable)?
                    .ok_or(S::NOT_FOUND)?
            };
            let resolved = match state.vink.resolve_tag(&key).await {
                Ok(tag) => tag,
                Err(CatalogReadError::NotFound) if parts[0] == "the" => {
                    return Ok(Document::neutral(S::NOT_FOUND));
                }
                Err(CatalogReadError::NotFound) => return Err(S::NOT_FOUND),
                Err(_) => return Err(S::SERVICE_UNAVAILABLE),
            };
            let tag = TagResolutionView::from(&resolved).tag;
            let mut doc = Document::public(Page::Tag.href(&tag.tag_id, Some(&tag.label)));
            doc.index = tag.status == "active";
            doc.tag = Some(encode_segment(&tag.slug));
            Ok(doc)
        }
        [profile] | [profile, _] if profile.starts_with('@') => {
            let name = &profile[1..];
            if !handle::valid(name) {
                return Err(S::NOT_FOUND);
            }
            let direction = match parts.get(1) {
                Some(segment) => Some(FollowDirection::parse_web(segment).ok_or(S::NOT_FOUND)?),
                None => None,
            };
            Ok(
                match store
                    .public_handle_target(name, direction)
                    .await
                    .map_err(unavailable)?
                {
                    None => Document::neutral(S::NOT_FOUND),
                    Some((None, _)) => Document::neutral(S::GONE),
                    Some((Some(current), public)) => {
                        if !handle::valid(&current) {
                            return Err(S::SERVICE_UNAVAILABLE);
                        }
                        let mut target = format!("/@{current}");
                        if let Some(d) = direction {
                            target.push('/');
                            target.push_str(d.api_segment());
                        }
                        let mut doc = Document::public(target);
                        doc.index = public;
                        if !public {
                            doc.status = S::FORBIDDEN;
                            // The handle is public even for a private list. Only the target may render it.
                        }
                        doc
                    }
                },
            )
        }
        _ => Err(S::NOT_FOUND),
    }
}

fn navigation(path: &str, raw: &str) -> String {
    let mut pairs = form_urlencoded::Serializer::new(String::new());
    let mut seen = std::collections::HashSet::new();
    let mut tags = 0;
    for (key, value) in form_urlencoded::parse(raw.as_bytes()) {
        if value.is_empty() || value.chars().any(char::is_control) {
            continue;
        }
        let key = match key.as_ref() {
            "nhan-xet" => "comment",
            "ban-tham" => "endorsement-revision",
            "bo-suu-tap" => "collection",
            "trang-bo-suu-tap" => "collection-cursor",
            other => other,
        };
        let reader = path.starts_with("/w/");
        let allowed = match key {
            "cursor" => path != "/sketches" && !path.starts_with("/sketches/"),
            "tag" if path == "/sketches" => {
                tags += 1;
                tags == 1
            }
            "tag" => {
                tags += 1;
                (reader || path.starts_with("/tags/"))
                    && tags <= crate::domain::discovery::MAX_FILTER_REFS
            }
            "q" | "mode" | "search" | "from_tag" => reader || path.starts_with("/tags/"),
            "collection-cursor" => {
                reader || path.starts_with("/collections/") || path.starts_with("/@")
            }
            "comment" | "endorsement-revision" | "collection" => {
                reader && canonical_uuid(&value).is_some()
            }
            _ => false,
        };
        if allowed && (key == "tag" || seen.insert(key.to_owned())) {
            pairs.append_pair(key, &value);
        }
    }
    let query = pairs.finish();
    if query.is_empty() {
        path.to_owned()
    } else {
        format!("{path}?{query}")
    }
}

pub(super) async fn probe(State(state): State<AppState>, req: Request, next: Next) -> Response {
    if req.method() != Method::HEAD || !req.headers().contains_key("x-vink-document") {
        return next.run(req).await;
    }
    respond(state, req, next, true).await
}

/// The public document lookup failed before SSR. Render the route's retry UI without
/// issuing a second read that could disagree with this response.
#[cfg(feature = "legacy-ssr")]
#[derive(Clone, Copy)]
pub(super) struct DocumentUnavailable;

#[cfg(feature = "legacy-ssr")]
pub(super) async fn render(State(state): State<AppState>, req: Request, next: Next) -> Response {
    let probe = req.method() == Method::HEAD && req.headers().contains_key("x-vink-document");
    respond(state, req, next, probe).await
}

async fn respond(state: AppState, mut req: Request, next: Next, probe: bool) -> Response {
    let path = req.uri().path().to_owned();
    if !candidate(&path) {
        return next.run(req).await;
    }
    // Caddy forwards the canonical Host. Never trust a caller's authority as a redirect base.
    let authority = state
        .public_origin
        .split_once("://")
        .map(|(_, host)| host.trim_end_matches('/'))
        .unwrap_or_default();
    let host = req
        .headers()
        .get(header::HOST)
        .map(|h| h.to_str().unwrap_or_default())
        .or_else(|| req.uri().authority().map(|a| a.as_str()));
    let www =
        host.is_some_and(|h| h.eq_ignore_ascii_case("www.vink.forum")) && authority == "vink.forum";
    let foreign = host.is_some_and(|h| {
        !h.eq_ignore_ascii_case(authority)
            && !www
            && !h
                .parse::<axum::http::uri::Authority>()
                .is_ok_and(|a| matches!(a.host(), "127.0.0.1" | "localhost" | "[::1]"))
    });
    let doc = if foreign {
        Err(S::NOT_FOUND)
    } else if matches!(*req.method(), Method::GET | Method::HEAD) {
        tokio::time::timeout(
            std::time::Duration::from_secs(4),
            resolve(&state, &path, !probe),
        )
        .await
        .unwrap_or(Err(S::SERVICE_UNAVAILABLE))
    } else {
        Err(S::METHOD_NOT_ALLOWED)
    };
    let filtered = path == "/sketches"
        && req
            .uri()
            .query()
            .is_some_and(|q| form_urlencoded::parse(q.as_bytes()).any(|(key, _)| key == "tag"));
    let index = !filtered && doc.as_ref().is_ok_and(|doc| doc.index);
    let mut response = match doc {
        #[cfg(feature = "legacy-ssr")]
        Err(S::SERVICE_UNAVAILABLE)
            if !probe
                && (path.starts_with("/@")
                    || path == "/sketches"
                    || path.starts_with("/sketches/")) =>
        {
            req.extensions_mut().insert(DocumentUnavailable);
            let mut response = next.run(req).await;
            *response.status_mut() = S::SERVICE_UNAVAILABLE;
            response
        }
        Err(S::SERVICE_UNAVAILABLE) if !probe => {
            let body = concat!(
                "<!doctype html><html lang=\"vi\"><head><meta charset=\"utf-8\">",
                "<meta name=\"robots\" content=\"noindex, nofollow\"><title>Vink</title>",
                "</head><body><main><h1>Tạm thời chưa đọc được</h1>",
                "<p>Vui lòng tải lại trang sau.</p></main></body></html>"
            );
            (S::SERVICE_UNAVAILABLE, axum::response::Html(body)).into_response()
        }
        Err(code) => code.into_response(),
        Ok(doc) => {
            let tag = doc
                .tag
                .as_deref()
                .and_then(|v| HeaderValue::from_str(v).ok());
            let mut result = if let Some(target) = doc.path.as_deref().filter(|p| *p != path || www)
            {
                let location = navigation(target, req.uri().query().unwrap_or_default());
                let location = if www {
                    format!("https://vink.forum{location}")
                } else {
                    location
                };
                match HeaderValue::from_str(&location) {
                    Ok(value) => {
                        (S::MOVED_PERMANENTLY, [(header::LOCATION, value)]).into_response()
                    }
                    Err(_) => S::SERVICE_UNAVAILABLE.into_response(),
                }
            } else if probe {
                doc.status.into_response()
            } else {
                #[cfg(feature = "legacy-ssr")]
                if let Some(read) = doc.sketch {
                    req.extensions_mut().insert(read);
                }
                req.headers_mut().remove("x-vink-tag-key");
                if let Some(key) = &tag {
                    req.headers_mut().insert("x-vink-tag-key", key.clone());
                }
                next.run(req).await
            };
            if result.status() == S::OK {
                if let Some(key) = tag {
                    result.headers_mut().insert("x-vink-tag-key", key);
                }
                if probe
                    && doc.index
                    && let Some(canonical) = doc.path.and_then(|p| HeaderValue::from_str(&p).ok())
                {
                    result.headers_mut().insert("x-vink-public-path", canonical);
                }
            }
            result
        }
    };
    let index = index && response.status() == S::OK;
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if !index {
        headers.insert(
            "x-robots-tag",
            HeaderValue::from_static("noindex, nofollow"),
        );
    }
    response
}
