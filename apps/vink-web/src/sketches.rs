//! Pure presentation rules shared across the two transports.
use crate::contract::sketches::{Detail, Link};
use vink_public_url::{canonical_uuid, encode_segment, valid_sketch_slug};

pub fn link_is_valid(link: &Link) -> bool {
    canonical_uuid(&link.id).as_ref() == Some(&link.id) && valid_sketch_slug(&link.slug)
}

/// A newer schema or an unresolved attribution must never look like editorial prose.
pub fn readable(id: &str, detail: &Detail) -> bool {
    detail.link.id == id
        && link_is_valid(&detail.link)
        && detail.schema_version == 1
        && detail.ending.kind == "write_prompt"
        && detail
            .frames
            .iter()
            .flat_map(|frame| &frame.blocks)
            .all(|b| match b.voice.as_str() {
                "work" => detail
                    .sources
                    .iter()
                    .any(|s| Some(&s.id) == b.source.as_ref()),
                "editor" => true,
                _ => false,
            })
}

pub fn report_href(title: &str, canonical: &str) -> String {
    // Contact of the terms page. Never accept headers from authored copy.
    let subject = encode_segment(&format!(
        "Báo sai sót về Nét “{}”",
        title.replace(['\r', '\n'], " ")
    ));
    format!(
        "mailto:vink.forum@gmail.com?subject={subject}&body={}",
        encode_segment(canonical)
    )
}

/// Activate this destination with the list route in #1522.
#[cfg(test)]
fn tag_href(slug: &str) -> String {
    format!("/sketches?tag={}", encode_segment(slug))
}

#[test]
fn sketch_link_contracts() {
    assert_eq!(
        tag_href("thơ-đường"),
        "/sketches?tag=th%C6%A1-%C4%91%C6%B0%E1%BB%9Dng"
    );
    let href = report_href("A&b=?#\ncc:", "https://example.org/a");
    assert!(href.contains("A%26b%3D%3F%23%20cc%3A"));
    assert_eq!(href.matches('&').count(), 1);
}
