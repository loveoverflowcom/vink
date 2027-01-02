//! Safe internal `next` return-target validation shared between Product Web and App.
//!
//! Rejects external origins, protocol-relative URLs, encoded separators, dot segments, fragments,
//! control characters and oversized values, and canonicalizes legacy Vietnamese paths.

use crate::canonical_uuid;

/// Upper bound on an internal `next` return target, in bytes (`google-sign-in.md` §6).
const MAX_INTERNAL_NEXT_BYTES: usize = 512;

pub const FOLLOWING_HREF: &str = "/?mode=following";
pub const DESK_NEW_PATH: &str = "/desk/new";

/// Exactly one raw UUID. Do not decode a second time after unwrapping `next`.
pub fn desk_sketch_id(query: &str) -> Option<String> {
    canonical_uuid(query.strip_prefix("sketch=")?)
}

pub fn sketch_write_href(id: &str) -> Option<String> {
    Some(format!("{DESK_NEW_PATH}?sketch={}", canonical_uuid(id)?))
}

const DESK_PATH: &str = "/desk";
const DESK_DRAFTS_HREF: &str = "/desk?tab=drafts";

pub fn valid_canonical_handle(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 40
        && raw.split('-').all(|group| {
            !group.is_empty()
                && group
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// Public return targets can never enter a private profile view.
pub fn safe_profile_return(raw: &str) -> Option<String> {
    safe_profile_return_with(raw, |_, _| false)
}

/// [`safe_profile_return`] plus the segments `also(handle, segment)` admits. A caller that knows
/// the viewer uses it to let an author back into their own private list.
pub fn safe_profile_return_with(
    raw: &str,
    also: impl FnOnce(&str, &str) -> bool,
) -> Option<String> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("/@")?;
    if rest.contains('\\') || rest.contains('?') || rest.contains('#') {
        return None;
    }
    match rest.split_once('/') {
        None => valid_canonical_handle(rest).then(|| format!("/@{rest}")),
        Some((handle, segment)) => {
            if segment.contains('/') {
                return None;
            }
            let valid_seg = matches!(
                segment,
                "followers" | "following" | "nguoi-theo-doi" | "dang-theo-doi"
            ) || also(handle, segment);
            (valid_seg && valid_canonical_handle(handle)).then(|| format!("/@{handle}/{segment}"))
        }
    }
}

/// Parses and canonicalizes the query parameters of a `/desk` return link.
pub fn parse_valid_desk_query(query: &str) -> Option<String> {
    let (mut review, mut revision, mut decision) = (None, None, None);
    for (key, value) in form_urlencoded::parse(query.trim_start_matches('?').as_bytes()) {
        let slot = match key.as_ref() {
            "review" => &mut review,
            "revision" => &mut revision,
            "decision" => &mut decision,
            _ => continue,
        };
        if slot.replace(value.into_owned()).is_some() {
            return None;
        }
    }
    let review = canonical_uuid(review.as_deref()?)?;
    let mut out = form_urlencoded::Serializer::new(String::new());
    out.append_pair("review", &review);
    match (revision, decision) {
        (None, None) => Some(out.finish()),
        (Some(rev), Some(ver)) => {
            let rev = canonical_uuid(&rev)?;
            let ver = ver.parse::<i64>().ok().filter(|v| *v > 0)?;
            out.append_pair("revision", &rev)
                .append_pair("decision", &ver.to_string());
            Some(out.finish())
        }
        _ => None,
    }
}

/// Validates a return URL for `/desk` (accepts canonical `/desk` and legacy `/ban-viet`).
fn desk_return_href(next: &str) -> Option<String> {
    if next == DESK_PATH || next == "/ban-viet" {
        return Some(DESK_PATH.to_owned());
    }
    if next == DESK_NEW_PATH {
        return Some(DESK_NEW_PATH.to_owned());
    }
    if let Some(query) = next.strip_prefix("/desk/new?") {
        return sketch_write_href(&desk_sketch_id(query)?);
    }
    if next == DESK_DRAFTS_HREF {
        return Some(DESK_DRAFTS_HREF.to_owned());
    }
    let query = next
        .strip_prefix("/desk?")
        .or_else(|| next.strip_prefix("/ban-viet?"))?;
    let normalized = parse_valid_desk_query(query)?;
    Some(format!("{DESK_PATH}?{normalized}"))
}

/// Validates a return URL for a submitted revision (canonical or legacy).
pub fn submitted_return_href(next: &str) -> Option<String> {
    let (work, revision) = next
        .strip_prefix("/desk/")
        .and_then(|rest| rest.split_once("/revisions/"))
        .or_else(|| {
            next.strip_prefix("/ban-viet/")
                .and_then(|rest| rest.split_once("/ban/"))
        })?;
    let work = canonical_uuid(work)?;
    let revision = canonical_uuid(revision)?;
    Some(format!("{DESK_PATH}/{work}/revisions/{revision}"))
}

/// Validates a return URL for an author profile or relationship list.
fn profile_return_next_href(next: &str) -> Option<String> {
    if next.contains('%') || next.bytes().any(|b| b <= 0x1f || b == 0x7f) {
        return None;
    }
    safe_profile_return(next)
}

/// Typed internal `next` parser. Rejects external origins, protocol-relative URLs, encoded
/// separators, dot segments, oversized values and unknown destinations. Never returns a value
/// usable as an open redirect.
pub fn safe_internal_next(next: &str) -> Option<String> {
    if next.is_empty()
        || next.len() > MAX_INTERNAL_NEXT_BYTES
        || !next.starts_with('/')
        || next.starts_with("//")
        || next.contains('\\')
        || next.contains('#')
        || next.bytes().any(|b| b <= 0x1f || b == 0x7f)
    {
        return None;
    }
    let lower = next.to_ascii_lowercase();
    if lower.contains("%2f") || lower.contains("%5c") || lower.contains("%2e") {
        return None;
    }
    if next == FOLLOWING_HREF {
        return Some(next.to_owned());
    }
    desk_return_href(next)
        .or_else(|| submitted_return_href(next))
        .or_else(|| profile_return_next_href(next))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_editor_only_accepts_a_single_literal_sketch_uuid() {
        let id = "e1111111-1111-4111-8111-111111111111";
        let href = sketch_write_href(id).unwrap();
        assert_eq!(
            safe_internal_next("/desk/new").as_deref(),
            Some("/desk/new")
        );
        assert_eq!(
            safe_internal_next(&href.replace("e111", "E111")),
            Some(href.clone())
        );
        for bad in [
            "/desk/new/".to_owned(),
            "/desk/new?".to_owned(),
            "/desk/new?sketch=invalid".to_owned(),
            "/desk/new?sketch=//example.org".to_owned(),
            format!("{href}&sketch={id}"),
            format!("{href}&next=/desk"),
            format!("{href}&text=hello"),
            format!("{href}#fragment"),
            format!("{href}%252f"),
            format!("/desk/new?%73ketch={id}"),
            format!("/desk/new?next={href}"),
        ] {
            assert_eq!(safe_internal_next(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn safe_internal_next_bounds_length_and_rejects_nested_or_hostile_targets() {
        assert_eq!(safe_internal_next("/desk").as_deref(), Some("/desk"));
        assert_eq!(
            safe_internal_next("/desk?tab=drafts").as_deref(),
            Some("/desk?tab=drafts")
        );
        assert_eq!(safe_internal_next("/ban-viet").as_deref(), Some("/desk"));
        assert_eq!(
            safe_internal_next("/?mode=following").as_deref(),
            Some("/?mode=following")
        );
        assert_eq!(
            safe_internal_next("/@an-nhien").as_deref(),
            Some("/@an-nhien")
        );
        let work = "33333333-3333-4333-8333-333333333333";
        let oversized = format!(
            "/desk?review={work}&pad={}",
            "a".repeat(MAX_INTERNAL_NEXT_BYTES)
        );
        assert_eq!(safe_internal_next(&oversized), None);
        for hostile in [
            "",
            "https://evil.example/me",
            "//evil.example/desk",
            "/\\evil.example",
            "/%2f/evil.example",
            "/%252f/evil.example",
            "/desk/%2e%2e/me",
            "/@an-nhien/da-luu",
            "/me",
            "/settings",
            "/desk#frag",
            "/desk\nLocation: https://evil.example",
        ] {
            assert_eq!(safe_internal_next(hostile), None, "must reject {hostile:?}");
        }
    }
}
