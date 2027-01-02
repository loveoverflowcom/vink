//! Canonical public paths shared by Web, API-only document reads and sitemap.
//! Callers supply only the current public projection; an absent title means lookup by ID.
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

mod next;
pub use next::{
    DESK_NEW_PATH, FOLLOWING_HREF, desk_sketch_id, parse_valid_desk_query, safe_internal_next,
    safe_profile_return, safe_profile_return_with, sketch_write_href, submitted_return_href,
    valid_canonical_handle,
};

const SEGMENT_ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub const MAX_SLUG_BYTES: usize = 80;

/// Single-segment encoder matching RFC 3986 unreserved characters.
pub fn encode_segment(value: &str) -> String {
    utf8_percent_encode(value, SEGMENT_ENCODE).to_string()
}

/// Canonical lowercase 36-character UUID check.
pub fn canonical_uuid(value: &str) -> Option<String> {
    (value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        }))
    .then(|| value.to_ascii_lowercase())
}

/// Nét slugs are edited with the revision, not generated from its title.
pub fn valid_sketch_slug(slug: &str) -> bool {
    slug.len() <= 160
        && slug.split('-').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

pub fn sketch_href(id: &str, slug: &str) -> String {
    format!("/sketches/{}/{}", encode_segment(id), encode_segment(slug))
}

/// ASCII descriptive slug for public hybrid URLs (VDR-CANONICAL-URLS@r1 §C).
pub fn ascii_slug(input: &str, fallback: &str) -> String {
    let mut slug = String::new();
    for ch in input.nfd().filter(|ch| !is_combining_mark(*ch)) {
        let ch = match ch {
            'đ' | 'Đ' => 'd',
            other => other.to_ascii_lowercase(),
        };
        if ch.is_ascii_lowercase() || ch.is_ascii_digit() {
            if slug.len() >= MAX_SLUG_BYTES {
                break;
            }
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') && slug.len() < MAX_SLUG_BYTES {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        fallback.to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[derive(Clone, Copy)]
pub enum Page {
    Work,
    Collection,
    Tag,
}
impl Page {
    pub fn href(self, id: &str, title: Option<&str>) -> String {
        let (prefix, fallback) = match self {
            Self::Work => ("w", "work"),
            Self::Collection => ("collections", "collection"),
            Self::Tag => ("tags", "tag"),
        };
        let mut path = format!("/{prefix}/{}", encode_segment(id));
        if let Some(title) = title {
            path.push('/');
            path.push_str(&ascii_slug(title, fallback));
        }
        path
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edited_sketch_slugs_are_one_bounded_segment() {
        assert!(valid_sketch_slug(&"n".repeat(160)));
        assert!(!valid_sketch_slug(&"n".repeat(161)));
        for slug in ["", "-a", "b-", "a--b", "A", "nét", "a/b", "a?b"] {
            assert!(!valid_sketch_slug(slug));
        }
        assert_eq!(sketch_href("id", "a/b?c"), "/sketches/id/a%2Fb%3Fc");
    }

    #[test]
    fn dynamic_data_cannot_select_a_staff_route() {
        for (page, prefix) in [
            (Page::Work, "w"),
            (Page::Collection, "collections"),
            (Page::Tag, "tags"),
        ] {
            let id = "/members?next=/system";
            let path = format!("/{prefix}/%2Fmembers%3Fnext%3D%2Fsystem");
            assert_eq!(page.href(id, None), path);
            assert_eq!(
                page.href(id, Some("Đường /feedback")),
                format!("{path}/duong-feedback")
            );
            assert!(canonical_uuid(id).is_none());
        }
    }
}
