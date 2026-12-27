//! The one rule for addresses a component may navigate to or load. Pure: no Leptos, no DOM.
//!
//! A browser reads `\` as `/`, so `/\host` leaves the site like `//host` does. It also
//! drops tabs and line breaks while parsing, so `java<tab>script:` still runs. Every filter below refuses them; an address that needs a backslash writes `%5C`.

/// Characters a browser rewrites or drops before it decides where an address points.
fn ambiguous(c: char) -> bool {
    c == '\\' || c.is_whitespace() || c.is_control()
}

/// `href` when it is a path on this site: one leading `/`, never a spelling of another host.
pub fn internal_path(href: &str) -> Option<&str> {
    (href.starts_with('/') && !href.starts_with("//") && !href.chars().any(ambiguous))
        .then_some(href)
}

/// `href` when it is a relative URL or http(s)/mailto; anything else (`javascript:`, `data:`,
/// protocol-relative `//host`, a backslash, embedded whitespace or control characters) is refused.
pub fn safe_href(href: &str) -> Option<&str> {
    let href = href.trim();
    if href.is_empty() || href.starts_with("//") || href.chars().any(ambiguous) {
        return None;
    }
    let end = href.find(['/', '?', '#']).unwrap_or(href.len());
    match href[..end].split_once(':') {
        None => Some(href),
        Some((scheme, _)) => ["http", "https", "mailto"]
            .iter()
            .any(|s| s.eq_ignore_ascii_case(scheme))
            .then_some(href),
    }
}

const IMAGE_SOURCES: [&str; 7] = [
    "https://",
    "http://",
    "blob:",
    "data:image/png;base64,",
    "data:image/jpeg;base64,",
    "data:image/webp;base64,",
    "data:image/gif;base64,",
];

/// `src` when it is https/http, an [`internal_path`], a `blob:` the adapter made, or an allowed
/// base64 raster `data:` URL; `None` (treated as failed) otherwise.
/// This checks URL syntax. The producer or adapter owns the delivered image format.
pub fn safe_image_src(src: &str) -> Option<&str> {
    let src = src.trim();
    if internal_path(src).is_some() {
        return Some(src);
    }
    let lower = src.to_ascii_lowercase();
    (!src.chars().any(ambiguous) && IMAGE_SOURCES.iter().any(|prefix| lower.starts_with(prefix)))
        .then_some(src)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shared with the Markdown filter in `vink-patterns`, so the filters cannot drift apart.
    const REFUSED: &[&str] = &include!("../../shared/fixtures/refused-addresses.rs");

    #[test]
    fn every_filter_refuses_the_shared_table() {
        for bad in REFUSED {
            assert_eq!(internal_path(bad), None, "internal_path {bad:?}");
            assert_eq!(safe_href(bad), None, "safe_href {bad:?}");
            assert_eq!(safe_image_src(bad), None, "safe_image_src {bad:?}");
        }
    }

    #[test]
    fn allowed_addresses_keep_working() {
        for path in ["/", "/tac-pham/1", "/@an-may?tag=tho#muc-1", "/a%5Cb"] {
            assert_eq!(internal_path(path), Some(path), "{path}");
            assert_eq!(safe_href(path), Some(path), "{path}");
            assert_eq!(safe_image_src(path), Some(path), "{path}");
        }
        for ok in [
            "tac-pham/1",
            "#muc-1",
            "?tag=tho",
            "https://vink.vn/a",
            "HTTP://x.y",
            "mailto:a@b.vn",
        ] {
            assert_eq!(safe_href(ok), Some(ok), "{ok}");
            assert_eq!(internal_path(ok), None, "{ok}");
        }
        for ok in [
            "https://vink.vn/a.png",
            "blob:https://vink.vn/1",
            "data:image/png;base64,AAAA",
            "DATA:image/webp;base64,AAAA",
        ] {
            assert_eq!(safe_image_src(ok), Some(ok), "{ok}");
        }
        for bad in [
            "data:image/svg+xml;base64,AAAA",
            "data:image/avif;base64,AAAA",
            "a.png\" onerror=\"x",
            "anh.png",
            "mailto:a@b.vn",
        ] {
            assert_eq!(safe_image_src(bad), None, "{bad}");
        }
    }

    #[test]
    fn surrounding_space_is_trimmed_by_the_component_filters_only() {
        assert_eq!(safe_href(" /toi "), Some("/toi"));
        assert_eq!(safe_image_src(" /a.png "), Some("/a.png"));
        assert_eq!(internal_path(" /toi"), None);
    }
}
