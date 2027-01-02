//! Canonical Product Web URLs, typed builders, safe `next` validation and static 301 rules.
//!
//! Shared between Product Web (CSR/hydrate/SSR) and Axum `legacy-ssr`. Worker parity against
//! `infra/cloudflare/production/worker.mjs` is guarded by the shared fixture at
//! `docs/architecture/canonical-urls-fixtures.json` (CHOICE-01 B, VDR-CANONICAL-URLS@r1).

use percent_encoding::percent_decode_str;
use vink_public_url::parse_valid_desk_query;
pub use vink_public_url::{
    MAX_SLUG_BYTES, Page, ascii_slug, canonical_uuid, encode_segment, safe_internal_next,
    submitted_return_href,
};

pub(crate) const WORK_PREFIX: &str = "/w/";
pub const HOME_PATH: &str = "/";
pub const ME_PATH: &str = "/me";
pub const ME_SAVED_PATH: &str = "/me/saved";
pub const ME_EDIT_PATH: &str = "/me/edit";
pub const ME_EDIT_HANDLE_HREF: &str = "/me/edit#dia-chi-tac-gia";
pub const ME_EDIT_LEGACY_PRIVACY_HREF: &str = "/me/edit#quyen-rieng-tu";
pub const SETTINGS_PATH: &str = "/settings";
pub const SETTINGS_ACCOUNT_PATH: &str = "/settings/account";
pub const SETTINGS_ACCOUNT_DELETE_PATH: &str = "/settings/account/delete";
pub const SETTINGS_PRIVACY_PATH: &str = "/settings/privacy";
pub const DESK_PATH: &str = "/desk";
pub const DESK_COLLECTIONS_PATH: &str = "/desk/collections";
pub const NOTIFICATIONS_PATH: &str = "/notifications";
pub const MODERATION_PATH: &str = "/moderation";
/// Public documents of the operator (#1238). `/settings/privacy` stays the member's own setting.
pub const PRIVACY_PATH: &str = "/privacy";
pub const TERMS_PATH: &str = "/terms";
pub const PRIVATE_ROBOTS_CONTENT: &str = "noindex, nofollow";

pub use vink_public_url::DESK_NEW_PATH;

pub fn desk_draft_href(work_id: &str) -> String {
    format!("{DESK_PATH}/{}", encode_segment(work_id))
}

/// The author's read-only view of their draft (#1153), beside its editor.
pub fn desk_draft_read_href(work_id: &str) -> String {
    format!("{DESK_PATH}/{}/read", encode_segment(work_id))
}

/// Bàn viết tab URL (VDR-DESK-TABS@r1): “Đã đăng” is the default and keeps the bare path.
pub fn desk_tab_href(tab: crate::author_works::DeskTab) -> String {
    match tab {
        crate::author_works::DeskTab::Published => DESK_PATH.to_owned(),
        tab => format!("{DESK_PATH}?tab={}", tab.value()),
    }
}

/// One submitted work in the Moderator's review pages (#1298).
pub(crate) fn moderation_case_href(case_id: &str) -> String {
    format!("{MODERATION_PATH}/cases/{}", encode_segment(case_id))
}

pub fn desk_review_href(work_id: &str) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("review", work_id);
    format!("{DESK_PATH}?{}", query.finish())
}

pub fn desk_decision_review_href(work_id: &str, revision_id: &str, version: i64) -> String {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query
        .append_pair("review", work_id)
        .append_pair("revision", revision_id)
        .append_pair("decision", &version.to_string());
    format!("{DESK_PATH}?{}", query.finish())
}

pub fn desk_submitted_revision_href(work_id: &str, revision_id: &str) -> String {
    format!(
        "{DESK_PATH}/{}/revisions/{}",
        encode_segment(work_id),
        encode_segment(revision_id)
    )
}

pub fn notification_comment_decision_href(comment_id: &str, version: i64) -> String {
    format!(
        "{NOTIFICATIONS_PATH}/comments/{}/{version}",
        encode_segment(comment_id)
    )
}

pub fn notification_work_endorsers_href(work_id: &str, revision_id: &str) -> String {
    format!(
        "{NOTIFICATIONS_PATH}/works/{}/endorsers/{}",
        encode_segment(work_id),
        encode_segment(revision_id)
    )
}

pub fn me_sign_in_href(next: Option<&str>) -> String {
    match next.and_then(safe_internal_next) {
        Some(target) => {
            let mut query = url::form_urlencoded::Serializer::new(String::new());
            query.append_pair("next", &target);
            format!("{ME_PATH}?{}", query.finish())
        }
        None => ME_PATH.to_owned(),
    }
}

/// Validates and decodes one raw path segment. Refuses encoded slashes, backslashes, dot segments,
/// invalid percent-encoding, control bytes and whitespace.
fn decode_safe_segment(raw: &str) -> Option<String> {
    if raw.is_empty() || raw == "." || raw == ".." {
        return None;
    }
    let bytes = raw.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b <= 0x1f || b == 0x7f || matches!(b, b'/' | b'\\' | b'?' | b'#' | b' ') {
            return None;
        }
        if b == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = hex_digit(bytes[i + 1])?;
            let lo = hex_digit(bytes[i + 2])?;
            let decoded = (hi << 4) | lo;
            if decoded <= 0x1f || decoded == 0x7f || matches!(decoded, b'/' | b'\\' | b'?' | b'#') {
                return None;
            }
            i += 3;
            continue;
        }
        i += 1;
    }
    let decoded = percent_decode_str(raw).decode_utf8().ok()?.into_owned();
    if decoded.is_empty()
        || decoded == "."
        || decoded == ".."
        || decoded
            .bytes()
            .any(|b| b <= 0x1f || b == 0x7f || matches!(b, b'/' | b'\\' | b'?' | b'#'))
    {
        return None;
    }
    Some(decoded)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn has_unsafe_path_syntax(path: &str) -> bool {
    !path.starts_with('/')
        || path.contains("//")
        || path.contains('\\')
        || path
            .bytes()
            .any(|b| b <= 0x1f || b == 0x7f || matches!(b, b'?' | b'#'))
}

fn parse_valid_decision_pair(query: &str) -> Option<(String, i64)> {
    let (mut revision, mut decision) = (None, None);
    for (key, value) in url::form_urlencoded::parse(query.trim_start_matches('?').as_bytes()) {
        let slot = match key.as_ref() {
            "revision" => &mut revision,
            "decision" => &mut decision,
            _ => continue,
        };
        if slot.replace(value.into_owned()).is_some() {
            return None;
        }
    }
    let rev = canonical_uuid(revision.as_deref()?)?;
    let ver = decision
        .as_deref()?
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)?;
    Some((rev, ver))
}

pub(crate) fn single_query_param(query: &str, name: &str) -> Option<String> {
    let mut found = None;
    for (key, value) in url::form_urlencoded::parse(query.trim_start_matches('?').as_bytes()) {
        if key == name && found.replace(value.into_owned()).is_some() {
            return None;
        }
    }
    found
}

/// Parse the raw query once. A second decoding would turn a nested %252F into a path separator.
pub(crate) fn me_next(query: &str) -> Option<String> {
    single_query_param(query, "next").and_then(|raw| safe_internal_next(&raw))
}

fn me_location_with_next(query: &str) -> String {
    match me_next(query) {
        Some(next) => me_sign_in_href(Some(&next)),
        None => ME_PATH.to_owned(),
    }
}

fn desk_location_with_query(query: &str) -> String {
    match parse_valid_desk_query(query) {
        Some(normalized) => format!("{DESK_PATH}?{normalized}"),
        None => DESK_PATH.to_owned(),
    }
}

/// Resolves static legacy Product paths and trailing slashes on canonical private paths to their
/// single-hop HTTP 301 target. Returns `None` for already-canonical URLs, public routes awaiting
/// PR 2, `/@handle/da-luu` (owner-verified exception), API/asset routes and hostile inputs.
pub fn resolve_static_redirect(path: &str, query: &str) -> Option<String> {
    if has_unsafe_path_syntax(path) {
        return None;
    }
    let trailing_slash = path.len() > 1 && path.ends_with('/');
    let trimmed = if trailing_slash {
        &path[..path.len() - 1]
    } else {
        path
    };
    let raw_segments: Vec<&str> = trimmed.split('/').skip(1).collect();
    if raw_segments.iter().any(|s| s.is_empty()) {
        return None;
    }

    match raw_segments.as_slice() {
        // Legacy account & settings routes
        ["toi"] => {
            let mode = single_query_param(query, "quan-ly");
            let location = match mode.as_deref() {
                Some("tai-khoan") => SETTINGS_ACCOUNT_PATH.to_owned(),
                Some("xoa") => SETTINGS_ACCOUNT_DELETE_PATH.to_owned(),
                Some("cai-dat") => SETTINGS_PATH.to_owned(),
                Some("da-luu") => ME_SAVED_PATH.to_owned(),
                _ => me_location_with_next(query),
            };
            Some(location)
        }
        ["toi", "quyen-rieng-tu"] => Some(SETTINGS_PRIVACY_PATH.to_owned()),
        ["toi", "chinh-ho-so"] => Some(ME_EDIT_PATH.to_owned()),
        ["toi", "dia-chi"] => Some(ME_EDIT_HANDLE_HREF.to_owned()),

        // Legacy Desk routes (collections MUST precede `:id`)
        ["ban-viet"] => Some(desk_location_with_query(query)),
        ["ban-viet", "bo-suu-tap"] => Some(DESK_COLLECTIONS_PATH.to_owned()),
        ["ban-viet", id] => {
            let id = decode_safe_segment(id)?;
            Some(desk_draft_href(&id))
        }
        ["ban-viet", id, "kiem-duyet"] => {
            let id = decode_safe_segment(id)?;
            let work = canonical_uuid(&id).unwrap_or(id);
            let mut out = url::form_urlencoded::Serializer::new(String::new());
            out.append_pair("review", &work);
            if let Some((rev, ver)) = parse_valid_decision_pair(query) {
                out.append_pair("revision", &rev)
                    .append_pair("decision", &ver.to_string());
            }
            Some(format!("{DESK_PATH}?{}", out.finish()))
        }
        ["ban-viet", id, "ban", revision] => {
            let id = decode_safe_segment(id)?;
            let revision = decode_safe_segment(revision)?;
            Some(desk_submitted_revision_href(&id, &revision))
        }

        // Legacy Notifications routes (including endorsers split out of Reader)
        ["thong-bao"] => Some(NOTIFICATIONS_PATH.to_owned()),
        ["thong-bao", "nhan-xet", id, version] => {
            let id = decode_safe_segment(id)?;
            let version = decode_safe_segment(version)?;
            Some(format!(
                "{NOTIFICATIONS_PATH}/comments/{}/{}",
                encode_segment(&id),
                encode_segment(&version)
            ))
        }
        ["tac-pham", id, "tham", revision] => {
            let id = decode_safe_segment(id)?;
            let revision = decode_safe_segment(revision)?;
            Some(notification_work_endorsers_href(&id, &revision))
        }

        // Canonical private paths: normalize trailing slash only
        ["me"] if trailing_slash => Some(me_location_with_next(query)),
        ["me", "saved"] if trailing_slash => Some(ME_SAVED_PATH.to_owned()),
        ["me", "edit"] if trailing_slash => Some(ME_EDIT_PATH.to_owned()),
        ["settings"] if trailing_slash => Some(SETTINGS_PATH.to_owned()),
        ["settings", "account"] if trailing_slash => Some(SETTINGS_ACCOUNT_PATH.to_owned()),
        ["settings", "account", "delete"] if trailing_slash => {
            Some(SETTINGS_ACCOUNT_DELETE_PATH.to_owned())
        }
        ["settings", "privacy"] if trailing_slash => Some(SETTINGS_PRIVACY_PATH.to_owned()),
        ["privacy"] if trailing_slash => Some(PRIVACY_PATH.to_owned()),
        ["terms"] if trailing_slash => Some(TERMS_PATH.to_owned()),
        ["desk"] if trailing_slash => Some(desk_location_with_query(query)),
        ["desk", "collections"] if trailing_slash => Some(DESK_COLLECTIONS_PATH.to_owned()),
        ["desk", id] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            Some(desk_draft_href(&id))
        }
        ["desk", id, "read"] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            Some(desk_draft_read_href(&id))
        }
        ["desk", id, "revisions", revision] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            let revision = decode_safe_segment(revision)?;
            Some(desk_submitted_revision_href(&id, &revision))
        }
        ["moderation"] if trailing_slash => Some(MODERATION_PATH.to_owned()),
        ["moderation", "cases", id] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            Some(moderation_case_href(&id))
        }
        ["notifications"] if trailing_slash => Some(NOTIFICATIONS_PATH.to_owned()),
        ["notifications", "comments", id, version] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            let version = decode_safe_segment(version)?;
            Some(format!(
                "{NOTIFICATIONS_PATH}/comments/{}/{}",
                encode_segment(&id),
                encode_segment(&version)
            ))
        }
        ["notifications", "works", id, "endorsers", revision] if trailing_slash => {
            let id = decode_safe_segment(id)?;
            let revision = decode_safe_segment(revision)?;
            Some(notification_work_endorsers_href(&id, &revision))
        }
        _ => None,
    }
}

/// True for any Product HTML route whose responses must carry `X-Robots-Tag: noindex, nofollow`
/// and `Cache-Control: no-store`. Matches `privateDocument` in `worker.mjs`.
pub fn is_private_document(path: &str, query: &str) -> bool {
    let trimmed = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };
    if trimmed == "/" {
        return url::form_urlencoded::parse(query.trim_start_matches('?').as_bytes())
            .any(|(key, value)| key == "mode" && value == "following");
    }
    let parts: Vec<&str> = trimmed.split('/').skip(1).collect();
    match parts.as_slice() {
        [
            "me" | "settings" | "desk" | "moderation" | "notifications" | "toi" | "ban-viet"
            | "thong-bao",
            ..,
        ] => true,
        [author, "da-luu"] if author.starts_with('@') => true,
        ["tac-pham", _, "tham", _] => true,
        _ => false,
    }
}

/// True for any static legacy or canonical private HTML route where non-GET/HEAD methods must be
/// refused with `405 Method Not Allowed` (never redirected).
pub fn is_read_only_html_path(path: &str) -> bool {
    if has_unsafe_path_syntax(path) {
        return false;
    }
    if resolve_static_redirect(path, "").is_some() {
        return true;
    }
    let trimmed = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        path
    };
    let parts: Vec<&str> = trimmed.split('/').skip(1).collect();
    matches!(
        parts.as_slice(),
        ["me"]
            | ["me", "saved" | "edit"]
            | ["settings"]
            | ["settings", "account" | "privacy"]
            | ["settings", "account", "delete"]
            | ["privacy" | "terms"]
            | ["desk"]
            | ["desk", _]
            | ["desk", _, "read"]
            | ["desk", _, "revisions", _]
            | ["moderation"]
            | ["moderation", "cases", _]
            | ["notifications"]
            | ["notifications", "comments", _, _]
            | ["notifications", "works", _, "endorsers", _]
    )
}

/// Code groups that the hydrated app loads apart from its core (#490).
#[cfg(any(
    test,
    all(feature = "wasm-split", feature = "hydrate", target_family = "wasm")
))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SplitGroup {
    Account,
    Author,
    Sketches,
    Collection,
    Collections,
    Desk,
    Editor,
    Legal,
    ModeratorReview,
    Notifications,
    Profile,
}

/// The group that renders `path`, or `None` when the core does. Must agree with the router in
/// `lib.rs`: hydrating a page whose code is absent fails.
#[cfg(any(
    test,
    all(feature = "wasm-split", feature = "hydrate", target_family = "wasm")
))]
pub(crate) fn split_group(path: &str) -> Option<SplitGroup> {
    let segments: Vec<_> = path.split('/').filter(|part| !part.is_empty()).collect();
    Some(match segments[..] {
        ["w" | "tac-pham" | "the", _] | ["w" | "tags", _, _] => return None,
        ["sketches"] | ["sketches", _] | ["sketches", _, _] => SplitGroup::Sketches,
        ["collections" | "bo-suu-tap", _] | ["collections", _, _] => SplitGroup::Collection,
        ["desk", "collections"] => SplitGroup::Collections,
        ["desk"] | ["desk", _, "read"] | ["desk", _, "revisions", _] => SplitGroup::Desk,
        ["desk", _] => SplitGroup::Editor,
        ["moderation"] | ["moderation", "cases", _] => SplitGroup::ModeratorReview,
        ["notifications"]
        | ["notifications", "comments", _, _]
        | ["notifications", "works", _, "endorsers", _] => SplitGroup::Notifications,
        ["me", "edit"] | ["settings", "privacy"] => SplitGroup::Profile,
        ["me" | "settings"]
        | ["me", "saved"]
        | ["settings", "account"]
        | ["settings", "account", "delete"] => SplitGroup::Account,
        ["privacy" | "terms"] => SplitGroup::Legal,
        [_]
        | [
            _,
            "followers" | "nguoi-theo-doi" | "following" | "dang-theo-doi" | "da-luu",
        ] => SplitGroup::Author,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// The router, the split declarations and the loader's path table are three lists. A route
    /// missing from the last one would hydrate without its code.
    #[test]
    fn split_group_names_the_code_of_every_route() {
        use std::collections::BTreeMap;
        let split = include_str!("split_routes.rs");
        let mut owners = BTreeMap::from([("DraftEditor", "editor")]);
        for block in split.split("\nroute_group!(").skip(1) {
            let block = block.split_once("});").unwrap().0;
            let group = block.split_once(',').unwrap().0;
            for line in block.lines().skip(1).filter(|line| line.contains("=>")) {
                owners.insert(line.trim().split_once(':').unwrap().0, group);
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for tag in include_str!("lib.rs").split("<Route path=path!(\"").skip(1) {
            let (pattern, rest) = tag.split_once("\") view=").unwrap();
            let view = rest.split([' ', '/']).next().unwrap();
            let view = view.strip_prefix("route_views::").unwrap_or(view);
            let expected = owners.get(view).copied();
            let path: Vec<_> = pattern
                .split('/')
                .map(|part| if part.starts_with(':') { "@x" } else { part })
                .collect();
            let actual =
                split_group(&path.join("/")).map(|group| format!("{group:?}").to_lowercase());
            let expected_name = expected.map(|group| group.replace('_', ""));
            assert_eq!(actual, expected_name, "{pattern} renders {view}");
            seen.extend(expected);
        }
        assert_eq!(seen, owners.into_values().collect());
        assert_eq!(split_group("/a/b/c"), None);
    }

    #[derive(Deserialize)]
    struct Fixture {
        static_redirects: Vec<RedirectCase>,
        no_static_redirect: Vec<String>,
        private_documents: Vec<PrivateCase>,
        slug_vectors: Vec<SlugCase>,
    }

    #[derive(Deserialize)]
    struct RedirectCase {
        id: String,
        input: String,
        status: u16,
        location: String,
        private: bool,
    }

    #[derive(Deserialize)]
    struct PrivateCase {
        url: String,
        private: bool,
    }

    #[derive(Deserialize)]
    struct SlugCase {
        input: String,
        fallback: String,
        expected: String,
    }

    fn fixture() -> Fixture {
        serde_json::from_str(include_str!(
            "../../../docs/architecture/canonical-urls-fixtures.json"
        ))
        .expect("canonical URLs fixture parses")
    }

    fn split_url(raw: &str) -> (&str, &str) {
        let without_hash = raw.split('#').next().unwrap_or(raw);
        without_hash.split_once('?').unwrap_or((without_hash, ""))
    }

    #[test]
    fn shared_fixture_static_redirects_match_and_never_loop() {
        let data = fixture();
        assert!(!data.static_redirects.is_empty());
        for case in &data.static_redirects {
            assert_eq!(case.status, 301, "{}", case.id);
            let (path, query) = split_url(&case.input);
            let actual = resolve_static_redirect(path, query);
            assert_eq!(
                actual.as_deref(),
                Some(case.location.as_str()),
                "case {} ({})",
                case.id,
                case.input
            );
            assert_eq!(
                is_private_document(path, query),
                case.private,
                "private classification on source {} ({})",
                case.id,
                case.input
            );
            let (dest_path, dest_query) = split_url(&case.location);
            assert_eq!(
                resolve_static_redirect(dest_path, dest_query),
                None,
                "redirect loop detected on {} -> {}",
                case.input,
                case.location
            );
            assert_eq!(
                is_private_document(dest_path, dest_query),
                case.private,
                "private classification on destination {} ({})",
                case.id,
                case.location
            );
        }
    }

    #[test]
    fn shared_fixture_non_redirect_and_hostile_paths_never_redirect() {
        let data = fixture();
        for raw in &data.no_static_redirect {
            let (path, query) = split_url(raw);
            assert_eq!(
                resolve_static_redirect(path, query),
                None,
                "must not statically redirect {raw}"
            );
        }
    }

    #[test]
    fn shared_fixture_private_documents_match() {
        let data = fixture();
        for case in &data.private_documents {
            let (path, query) = split_url(&case.url);
            assert_eq!(
                is_private_document(path, query),
                case.private,
                "private document mismatch for {}",
                case.url
            );
        }
    }

    #[test]
    fn shared_fixture_slug_vectors_match() {
        let data = fixture();
        for case in &data.slug_vectors {
            assert_eq!(
                ascii_slug(&case.input, &case.fallback),
                case.expected,
                "slug for {:?}",
                case.input
            );
            assert!(
                ascii_slug(&case.input, &case.fallback).len() <= MAX_SLUG_BYTES,
                "slug exceeds 80 ASCII bytes for {:?}",
                case.input
            );
        }
    }

    #[test]
    fn me_next_accepts_one_encoded_destination_only() {
        let target = "/desk/new?sketch=00000000-1519-4000-8000-000000000001";
        let sign_in = me_sign_in_href(Some(target));
        assert_eq!(
            sign_in,
            "/me?next=%2Fdesk%2Fnew%3Fsketch%3D00000000-1519-4000-8000-000000000001"
        );
        assert_eq!(
            me_next(sign_in.strip_prefix("/me").unwrap()).as_deref(),
            Some(target)
        );
        assert_eq!(
            me_next(&format!("{}%26next%3D%2Fdesk", &sign_in[3..])),
            None
        );
        assert_eq!(
            me_next("?google=ok&next=%2Fdesk%3Ftab%3Ddrafts").as_deref(),
            Some("/desk?tab=drafts")
        );
        for query in [
            "google=ok&next=%252Fdesk",
            "next=%2Fdesk&next=%2Fdesk",
            "next=%2Fdesk&ne%78t=%2F%40writer",
            "next=%2F%2Fexample.test",
        ] {
            assert_eq!(me_next(query), None, "{query}");
        }
    }

    #[test]
    fn safe_internal_next_refuses_external_and_canonicalizes_legacy() {
        let work = "33333333-3333-4333-8333-333333333333";
        let rev = "44444444-4444-4444-8444-444444444444";
        assert_eq!(safe_internal_next("/ban-viet").as_deref(), Some("/desk"));
        assert_eq!(safe_internal_next("/desk").as_deref(), Some("/desk"));
        assert_eq!(
            safe_internal_next("/desk?tab=drafts").as_deref(),
            Some("/desk?tab=drafts")
        );
        assert_eq!(safe_internal_next("/desk?tab=other"), None);
        assert_eq!(
            safe_internal_next(&format!("/ban-viet?review={work}")).as_deref(),
            Some(format!("/desk?review={work}").as_str())
        );
        assert_eq!(
            safe_internal_next(&format!("/ban-viet/{work}/ban/{rev}")).as_deref(),
            Some(format!("/desk/{work}/revisions/{rev}").as_str())
        );
        assert_eq!(
            safe_internal_next("/@an-nhien").as_deref(),
            Some("/@an-nhien")
        );
        assert_eq!(
            safe_internal_next("/?mode=following").as_deref(),
            Some("/?mode=following")
        );
        for hostile in [
            "",
            "https://evil.example/me",
            "//evil.example/desk",
            "/\\evil.example",
            "/%2f/evil.example",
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
