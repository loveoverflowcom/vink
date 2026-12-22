//! Markdown names: the author's title, the inferred label (#1106) and the legacy first-H1 witness.
//!
//! Dialect: CommonMark 0.31.2 core through `pulldown-cmark` with **no extensions** (no tables,
//! strikethrough, task lists, heading attributes, math or footnotes). The Markdown editor (#256)
//! and Reader (#264) must agree on this dialect and run the shared corpora in
//! `services/vink-app/tests/fixtures/title-authority/` before they render or edit Markdown.
//!
//! Title rule (#1106, proposed `VDR-DOCUMENT-SOURCE-FORMAT@r3`): only an H1 that is the **first
//! top-level block** (after blank lines) is the work's title ([`leading_h1_projection`]). ATX and
//! Setext count. An empty leading H1 means untitled; a later H1, an H1 in a quote or list, code,
//! raw HTML and an escaped `\#` are never the title.
//!
//! Legacy rule (#263, `VDR-DOCUMENT-SOURCE-FORMAT@r2`): the first H1 anywhere in the AST
//! ([`first_h1_projection`]). It is kept only as the witness that lets stored drafts and immutable
//! revisions written under r2 keep their title and hash; new saves never use it.
//!
//! Both projections flatten the same way: text, code spans, link labels and image alt text in
//! order; entities and escapes are decoded by the parser; inline HTML tags are dropped (never
//! executed or kept as markup); soft/hard breaks and tabs become one space. The caller applies
//! `Title::parse` (trim, NFC, forbidden characters, 200-character limit). Nothing is truncated and
//! the source is never rewritten. When the effective title is non-empty its block is the first H1
//! in source order under either rule.

pub mod media;
pub mod name;
pub mod submission;

pub use pulldown_cmark::{Event, HeadingLevel, Tag, TagEnd};
use pulldown_cmark::{Options, Parser};

/// The canonical grammar for both title extraction and document rendering.
pub fn commonmark(source: &str) -> Parser<'_> {
    Parser::new_ext(source, Options::empty())
}

/// Legacy r2 witness: flattened text of the first H1 anywhere in the AST, before `Title::parse`.
/// Empty when there is no H1 or the first H1 has no text. Stops parsing at the end of that heading.
pub fn first_h1_projection(source: &str) -> String {
    let mut events = commonmark(source).skip_while(|event| {
        !matches!(
            event,
            Event::Start(Tag::Heading {
                level: HeadingLevel::H1,
                ..
            })
        )
    });
    match events.next() {
        Some(_) => flatten_heading(&mut events),
        None => String::new(),
    }
}

/// The title rule: flattened text of the H1 that opens the document as its first top-level block,
/// before `Title::parse`. Empty when the first block is anything else or an empty H1. Reads only
/// that first block.
pub fn leading_h1_projection(source: &str) -> String {
    let mut events = commonmark(source);
    match events.next() {
        Some(Event::Start(Tag::Heading {
            level: HeadingLevel::H1,
            ..
        })) => flatten_heading(&mut events),
        _ => String::new(),
    }
}

/// Text of the heading whose `Start` was just read, up to its `End`.
fn flatten_heading<'a>(events: &mut impl Iterator<Item = Event<'a>>) -> String {
    let mut text = String::new();
    for event in events {
        match event {
            Event::End(TagEnd::Heading(_)) => break,
            Event::Text(part) | Event::Code(part) => {
                text.extend(part.chars().map(|c| if c == '\t' { ' ' } else { c }));
            }
            Event::SoftBreak | Event::HardBreak => text.push(' '),
            _ => {}
        }
    }
    text
}
