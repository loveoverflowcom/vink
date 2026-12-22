//! References from a Markdown source to the images Vink stores (WR-08, #1216).
//!
//! A reference is a CommonMark **image node** whose destination is exactly `vink-media:` followed
//! by a lowercase hyphenated UUID: `![Bến sông](vink-media:019b8000-0000-7000-8000-000000000001)`.
//! Reading the AST, not the text, is what keeps code, escaped markup, links and raw HTML out. The
//! description belongs to each position; the same image may be used many times.
//!
//! A reference names an image and proves nothing. A renderer shows an image only when the App also
//! lists it for that exact version; otherwise the description stays, as for any external URL.
//!
//! The corpus in `fixtures/media-references.json` fixes this grammar for every consumer.

use super::{Event, Tag, commonmark};

/// The reserved scheme of an internal image destination, colon included.
pub const MEDIA_SCHEME: &str = "vink-media:";

/// What the destination of one image node points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageTarget<'a> {
    /// Not Vink's: a remote or relative URL, never fetched for the author.
    External,
    /// The canonical UUID of a stored image.
    Media(&'a str),
    /// The reserved scheme with anything else after it, or the scheme in another case.
    Malformed,
}

pub fn image_target(destination: &str) -> ImageTarget<'_> {
    let reserved = destination
        .get(..MEDIA_SCHEME.len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case(MEDIA_SCHEME));
    if !reserved {
        return ImageTarget::External;
    }
    match destination.strip_prefix(MEDIA_SCHEME) {
        Some(id) if canonical_uuid(id) => ImageTarget::Media(id),
        _ => ImageTarget::Malformed,
    }
}

/// One spelling per image: 8-4-4-4-12 lowercase hexadecimal digits.
fn canonical_uuid(raw: &str) -> bool {
    raw.len() == 36
        && raw.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

/// The distinct internal references of one source, in order of first use.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaReferences {
    /// Canonical UUIDs.
    pub ids: Vec<String>,
    /// Destinations that use the reserved scheme without naming an image.
    pub malformed: Vec<String>,
}

impl MediaReferences {
    pub fn is_empty(&self) -> bool {
        self.ids.is_empty() && self.malformed.is_empty()
    }
}

/// Reads the internal references of a Markdown source.
pub fn media_references(source: &str) -> MediaReferences {
    let mut found = MediaReferences::default();
    // Every CommonMark image opens with these two literal characters; entities never do.
    if !source.contains("![") {
        return found;
    }
    let mut seen = std::collections::HashSet::new();
    for event in commonmark(source) {
        let Event::Start(Tag::Image { dest_url, .. }) = event else {
            continue;
        };
        let (list, name) = match image_target(&dest_url) {
            ImageTarget::External => continue,
            ImageTarget::Media(id) => (&mut found.ids, id),
            ImageTarget::Malformed => (&mut found.malformed, &*dest_url),
        };
        if seen.insert(name.to_owned()) {
            list.push(name.to_owned());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;
    use crate::name::{has_draft_text, markdown_label};

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        name: String,
        source: String,
        ids: Vec<String>,
        malformed: Vec<String>,
        /// Whether the source has enough text of its own to be saved as a draft.
        draft_text: bool,
    }

    fn corpus() -> Vec<Case> {
        serde_json::from_str(include_str!("../fixtures/media-references.json")).unwrap()
    }

    #[test]
    fn the_corpus_fixes_which_nodes_name_a_stored_image() {
        let cases = corpus();
        assert!(cases.iter().any(|case| !case.ids.is_empty()));
        assert!(cases.iter().any(|case| !case.malformed.is_empty()));
        for case in cases {
            assert_eq!(
                media_references(&case.source),
                MediaReferences {
                    ids: case.ids,
                    malformed: case.malformed,
                },
                "{}",
                case.name
            );
            assert_eq!(
                has_draft_text(&case.source),
                case.draft_text,
                "{}",
                case.name
            );
        }
    }

    /// WR-08: neither the description nor the ID of an image ever becomes a name.
    #[test]
    fn an_image_never_lends_its_text_to_a_label() {
        let image = "![Bến sông lúc sớm](vink-media:019b8000-0000-7000-8000-000000000001)";
        assert_eq!(markdown_label(image), "");
        assert_eq!(markdown_label(&format!("{image}\n\nMưa rơi")), "Mưa rơi");
        assert_eq!(markdown_label(&format!("Mưa {image}rơi")), "Mưa rơi");
    }

    #[test]
    fn a_destination_has_one_accepted_spelling() {
        let id = "019b8000-0000-7000-8000-00000000000a";
        assert_eq!(
            image_target(&format!("vink-media:{id}")),
            ImageTarget::Media(id)
        );
        for destination in [
            format!("Vink-Media:{id}"),
            format!("vink-media:{}", id.to_uppercase()),
            format!("vink-media:{}", id.replace('-', "")),
            format!("vink-media://{id}"),
            format!("vink-media:{id}?w=1"),
            format!("vink-media:{id}#a"),
            format!("vink-media: {id}"),
            format!("vink-media:{{{id}}}"),
            "vink-media:".into(),
            "vink-media:cho-tai-len".into(),
        ] {
            assert_eq!(
                image_target(&destination),
                ImageTarget::Malformed,
                "{destination}"
            );
        }
        for destination in [
            "",
            "vink-media",
            "vink-mediá:x",
            " vink-media:x",
            "/vink-media:x",
            "https://vink.test/vink-media:x",
            "vink%2Dmedia:x",
            "data:image/png;base64,AAAA",
        ] {
            assert_eq!(
                image_target(destination),
                ImageTarget::External,
                "{destination}"
            );
        }
    }
}
