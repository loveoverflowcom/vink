//! Pure presentation rules shared across the two transports.
use crate::contract::sketches::{Detail, Link, Summary, Tag};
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

pub fn tag_href(slug: &str) -> String {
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

/// The publication query owns order. Never derive categories from labels.
pub fn tag_counts(entries: &[Summary]) -> Vec<(Tag, usize)> {
    let mut counts: Vec<(Tag, usize)> = vec![];
    for tag in entries.iter().flat_map(|s| &s.tags) {
        if let Some((_, n)) = counts.iter_mut().find(|(t, _)| t.slug == tag.slug) {
            *n += 1;
        } else {
            counts.push((tag.clone(), 1));
        }
    }
    counts.sort_by(|(a, x), (b, y)| y.cmp(x).then_with(|| a.label.cmp(&b.label)));
    counts
}

pub fn offer_filter(counts: &[(Tag, usize)], total: usize) -> bool {
    counts.len() >= 2 && counts.iter().any(|(_, n)| *n < total)
}

pub fn row_tags(mut tags: Vec<Tag>, applied: Option<&str>) -> Vec<Tag> {
    if let Some(i) = tags.iter().position(|t| Some(t.slug.as_str()) == applied)
        && i >= 2
    {
        tags[..=i].rotate_right(1);
    }
    tags.truncate(2);
    tags
}

#[test]
fn only_useful_filters_and_visible_applied_tag() {
    let tag = |s: &str| Tag {
        slug: s.into(),
        label: s.into(),
    };
    let mut a = serde_json::from_str::<crate::contract::sketches::List>(include_str!(
        "../../../services/vink-app/contracts/http/v1/fixtures/sketches.list.json"
    ))
    .unwrap()
    .sketches
    .remove(0);
    a.tags = vec![tag("a")];
    let mut entries = vec![a.clone(), a];
    assert!(!offer_filter(&tag_counts(&entries), 2));
    entries[0].tags.push(tag("b"));
    assert!(offer_filter(&tag_counts(&entries), 2));
    entries[1].tags.push(tag("b"));
    assert!(!offer_filter(&tag_counts(&entries), 2));
    entries[1].tags.push(tag("mới"));
    assert_eq!(
        tag_counts(&entries),
        [(tag("a"), 2), (tag("b"), 2), (tag("mới"), 1)]
    );
    assert!(!offer_filter(&tag_counts(&entries[1..]), 1));
    assert_eq!(
        row_tags(entries.pop().unwrap().tags, Some("mới")),
        [tag("mới"), tag("a")]
    );
}
