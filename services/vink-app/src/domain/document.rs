//! All new drafts, saves and captures use the author's Markdown source (#1141).
//!
//! There is a single, unversioned representation (`VDR-DOCUMENT-SOURCE-FORMAT@r2`, product
//! decision 17/11/2026 "Replace hoàn toàn"). `source` keeps every byte the author wrote: Unicode
//! form (NFD stays NFD), emoji sequences, indentation, tabs, blank and whitespace-only lines and
//! line endings. Normalization only ever builds derived projections (title, search keys); it
//! never rewrites `source`.
//!
//! The format decides who owns the title ([`TitledDocument`]):
//! - [`DocumentFormat::Default`] (legacy only): a separate, explicit title; the body is literal text and a
//!   leading `#` is never read as Markdown.
//! - [`DocumentFormat::Markdown`]: the title is the H1 that opens the document as its first
//!   top-level block ([`markdown::leading_h1_projection`], #1106); there is no writable title field.
//!   Content stored under the r2 rule (first H1 anywhere, [`markdown::first_h1_projection`]) keeps
//!   its stored title on read; every new save uses the leading rule.
//!
//! While the title is empty, a [`Label`] inferred from the same format and source names the work
//! in private lists and search. It is never a title.
//!
//! Only Markdown is writable. Default is a historical reading witness.

pub mod excerpt;
pub mod markdown;

pub use excerpt::public_excerpt;

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;
use vink_markdown_text::name::{
    LABEL_MAX_CHARS, LABEL_MAX_GRAPHEMES, literal_label, markdown_label,
};

/// Content budget in Unicode scalar values after NFC, line breaks (`\n`, `\r`) excluded.
pub const MAX_DOCUMENT_CHARS: usize = 200_000;
/// Defensive byte cap on the raw source: 200 000 decomposed Vietnamese characters plus preserved
/// blank lines and indentation fit; unbounded payloads do not.
pub const MAX_SOURCE_BYTES: usize = 2_097_152;
pub const MAX_TITLE_CHARS: usize = 200;

/// The formats a document can have. Unknown names are refused, never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentFormat {
    Default,
    Markdown,
}

impl DocumentFormat {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Markdown => "markdown",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, DocumentError> {
        match raw {
            "default" => Ok(Self::Default),
            "markdown" => Ok(Self::Markdown),
            _ => Err(DocumentError::UnsupportedFormat(raw.to_owned())),
        }
    }
}

impl std::fmt::Display for DocumentFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical stored (PostgreSQL `jsonb`) and wire shape. Deserializing it validates nothing; use
/// [`Document::parse`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentData {
    pub format: String,
    pub source: String,
}

/// A validated document. Only the raw [`DocumentData`] shape deserializes; callers must use
/// [`Document::parse`] or [`Document::new`] to cross that trust boundary.
/// ```compile_fail
/// use vink_app_core::domain::document::Document;
/// let document: Document = serde_json::from_str(r#"{"format":"default","source":""}"#).unwrap();
/// ```
/// Lawful twin (stable rustdoc does not check `compile_fail` error codes): the raw shape
/// deserializes and only [`Document::parse`] turns it into a document.
/// ```
/// use vink_app_core::domain::document::{Document, DocumentData, DocumentFormat};
/// let data: DocumentData = serde_json::from_str(r#"{"format":"default","source":""}"#).unwrap();
/// let document: Document = Document::parse(data).unwrap();
/// assert_eq!(document, Document::empty(DocumentFormat::Default));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    format: DocumentFormat,
    source: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DocumentError {
    #[error("unsupported document format `{0}`")]
    UnsupportedFormat(String),
    #[error("legacy title cannot be preserved in Markdown")]
    InexactConversion,
    #[error("line {line} contains a control or Unicode line/paragraph separator character")]
    ForbiddenCharacter { line: usize },
    #[error("document exceeds {MAX_DOCUMENT_CHARS} characters")]
    TooLong,
    #[error("document source exceeds {MAX_SOURCE_BYTES} bytes")]
    TooManyBytes,
}

impl Document {
    pub fn empty(format: DocumentFormat) -> Self {
        Self {
            format,
            source: String::new(),
        }
    }

    pub fn new(format: DocumentFormat, source: impl Into<String>) -> Result<Self, DocumentError> {
        let source = source.into();
        validate_source(&source)?;
        Ok(Self { format, source })
    }

    pub fn parse(data: DocumentData) -> Result<Self, DocumentError> {
        Self::new(DocumentFormat::parse(&data.format)?, data.source)
    }

    pub fn format(&self) -> DocumentFormat {
        self.format
    }

    /// The exact authored text, byte for byte.
    pub fn source(&self) -> &str {
        &self.source
    }

    pub fn to_data(&self) -> DocumentData {
        DocumentData {
            format: self.format.as_str().to_owned(),
            source: self.source.clone(),
        }
    }
}

fn validate_source(source: &str) -> Result<(), DocumentError> {
    if source.len() > MAX_SOURCE_BYTES {
        return Err(DocumentError::TooManyBytes);
    }
    let mut line = 0usize;
    let mut after_cr = false;
    for c in source.chars() {
        match c {
            '\r' => line += 1,
            '\n' if !after_cr => line += 1,
            c if is_forbidden_in_source(c) => {
                return Err(DocumentError::ForbiddenCharacter { line });
            }
            _ => {}
        }
        after_cr = c == '\r';
    }
    let counted = source
        .nfc()
        .filter(|c| *c != '\n' && *c != '\r')
        .take(MAX_DOCUMENT_CHARS + 1)
        .count();
    if counted > MAX_DOCUMENT_CHARS {
        return Err(DocumentError::TooLong);
    }
    Ok(())
}

/// Tabs and line endings (`\n`, `\r`) are text; other control characters and the Unicode
/// line/paragraph separators would smuggle invisible structure into the source.
fn is_forbidden_in_source(c: char) -> bool {
    (c.is_control() && !matches!(c, '\t' | '\n' | '\r')) || c == '\u{2028}' || c == '\u{2029}'
}

/// A work title. Working drafts may be untitled; revisions require a title.
/// ```compile_fail
/// use vink_app_core::domain::document::Title;
/// let title: Title = serde_json::from_str(r#""a\nb""#).unwrap();
/// ```
/// Lawful twin: the same raw text must pass [`Title::parse`], which rejects the line break.
/// ```
/// use vink_app_core::domain::document::Title;
/// let raw: String = serde_json::from_str(r#""a\nb""#).unwrap();
/// assert!(Title::parse(&raw).is_err());
/// let _title: Title = Title::parse("Mưa").unwrap();
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Title(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TitleError {
    #[error("title contains a line break or control character")]
    ForbiddenCharacter,
    #[error("title exceeds {MAX_TITLE_CHARS} characters")]
    TooLong,
}

impl Title {
    /// Trims, normalizes to NFC and validates. The limit counts Unicode scalar values after NFC.
    pub fn parse(raw: &str) -> Result<Self, TitleError> {
        let title: String = raw.trim().nfc().collect();
        if title.chars().any(is_forbidden_in_title) {
            return Err(TitleError::ForbiddenCharacter);
        }
        if title.chars().count() > MAX_TITLE_CHARS {
            return Err(TitleError::TooLong);
        }
        Ok(Self(title))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

fn is_forbidden_in_title(c: char) -> bool {
    c.is_control() || c == '\u{2028}' || c == '\u{2029}'
}

/// What a private list shows for an untitled draft whose source has no visible text.
pub const UNTITLED_DRAFT: &str = "Bản nháp mới";

/// The label inferred from a document while its title is empty (#1106): the opening heading, the
/// first line of a stanza or the first sentence, at most 64 grapheme clusters. A display and search
/// projection only: never a title, never written into the source, the hash, history or the title
/// of a submitted revision. Empty when the source has no visible text.
/// ```compile_fail
/// use vink_app_core::domain::document::Label;
/// let label = Label("Tên giả".into());
/// ```
/// Lawful twin: a label is derived from a document, or checked when read back from storage.
/// ```
/// use vink_app_core::domain::document::{Document, DocumentFormat, Label};
/// let poem = Document::new(DocumentFormat::Markdown, "Mẹ về. Căn nhà lại sáng.").unwrap();
/// assert_eq!(Label::of(&poem).as_str(), "Mẹ về.");
/// assert_eq!(Label::parse_stored("Mẹ về.").unwrap(), Label::of(&poem));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LabelError {
    #[error("label is not trimmed NFC single-line text")]
    NotCanonical,
    #[error(
        "label exceeds {LABEL_MAX_GRAPHEMES} grapheme clusters or {LABEL_MAX_CHARS} characters"
    )]
    TooLong,
}

impl Label {
    pub fn of(document: &Document) -> Self {
        Self(match document.format() {
            DocumentFormat::Default => literal_label(document.source()),
            DocumentFormat::Markdown => markdown_label(document.source()),
        })
    }

    /// A stored projection must already be canonical; anything else is drift, never repaired.
    pub fn parse_stored(raw: &str) -> Result<Self, LabelError> {
        let canonical = raw.trim() == raw
            && raw.nfc().eq(raw.chars())
            && !raw.chars().any(|c| is_forbidden_in_title(c) || c == '\t');
        if !canonical {
            return Err(LabelError::NotCanonical);
        }
        if raw.graphemes(true).count() > LABEL_MAX_GRAPHEMES
            || raw.chars().count() > LABEL_MAX_CHARS
        {
            return Err(LabelError::TooLong);
        }
        Ok(Self(raw.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The name a private list shows: the author's title, else the stored label, else
/// [`UNTITLED_DRAFT`]. `label` is `None` while a row written before #1106 has no stored label yet.
pub fn display_name<'a>(title: &'a Title, label: Option<&'a Label>) -> &'a str {
    if !title.is_empty() {
        title.as_str()
    } else {
        label
            .map(Label::as_str)
            .filter(|label| !label.is_empty())
            .unwrap_or(UNTITLED_DRAFT)
    }
}

/// A document paired with the title its format authorizes. This is the only constructor of that
/// pair, so source and title cannot drift apart within one save, revision or read.
///
/// ```compile_fail
/// use vink_app_core::domain::document::{Document, DocumentFormat, Title, TitledDocument};
/// let content = TitledDocument { title: Title::parse("x").unwrap(),
///     document: Document::empty(DocumentFormat::Markdown) };
/// ```
/// Lawful twin: Markdown takes its title from the source and refuses a separate one.
/// ```
/// use vink_app_core::domain::document::{Document, DocumentFormat, TitleAuthorityError, TitledDocument};
/// let markdown = Document::new(DocumentFormat::Markdown, "# Mưa\n\nThân bài.").unwrap();
/// let content = TitledDocument::author(markdown.clone(), None).unwrap();
/// assert_eq!(content.title().as_str(), "Mưa");
/// assert_eq!(
///     TitledDocument::author(markdown, Some("Tên khác")),
///     Err(TitleAuthorityError::TitleNotWritable),
/// );
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TitledDocument {
    title: Title,
    document: Document,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TitleAuthorityError {
    #[error("title: {0}")]
    Title(#[from] TitleError),
    #[error("leading H1 in document.source: {0}")]
    MarkdownHeading(#[source] TitleError),
    #[error("a default document needs its separate title")]
    MissingTitle,
    #[error("a markdown document takes its title from its leading H1; a separate title is refused")]
    TitleNotWritable,
    #[error("stored title differs from the title the source authorizes")]
    StoredTitleMismatch,
}

impl TitledDocument {
    /// The authoring boundary. Default documents need `title` (it may be blank in a draft);
    /// Markdown documents must not send one: the leading H1 is the only title source, and a draft
    /// without one is untitled (its [`Label`] names it).
    pub fn author(document: Document, title: Option<&str>) -> Result<Self, TitleAuthorityError> {
        let title = match (document.format(), title) {
            (DocumentFormat::Default, Some(raw)) => Title::parse(raw)?,
            (DocumentFormat::Default, None) => return Err(TitleAuthorityError::MissingTitle),
            (DocumentFormat::Markdown, None) => markdown_title(document.source())?,
            (DocumentFormat::Markdown, Some(_)) => {
                return Err(TitleAuthorityError::TitleNotWritable);
            }
        };
        Ok(Self { title, document })
    }

    /// The stored boundary: a default title is the stored column; a Markdown title is derived again
    /// and must equal the stored projection, so a drifted row is an integrity error, not a rename.
    ///
    /// Rows written under r2 (#263) stored the first H1 anywhere in the AST. That projection is
    /// still accepted as a witness, so those drafts, immutable revisions and their content hashes
    /// read unchanged. When the two rules disagree the stored title equals exactly one of them, and
    /// a non-empty title always belongs to the first H1 in source order.
    pub fn from_stored(
        document: Document,
        stored_title: &str,
    ) -> Result<Self, TitleAuthorityError> {
        let stored = Title::parse(stored_title)?;
        if stored.as_str() != stored_title {
            return Err(TitleAuthorityError::StoredTitleMismatch);
        }
        if document.format() == DocumentFormat::Markdown {
            let source = document.source();
            let matches =
                |projection: String| Title::parse(&projection).is_ok_and(|title| title == stored);
            if !matches(markdown::leading_h1_projection(source))
                && !matches(markdown::first_h1_projection(source))
            {
                return Err(TitleAuthorityError::StoredTitleMismatch);
            }
        }
        Ok(Self {
            title: stored,
            document,
        })
    }

    /// #1141: project a stored literal into an editable buffer, without changing a row or
    /// reinterpreting a historical revision. The same projection is used for new captures.
    pub fn into_markdown(self) -> Result<Self, DocumentError> {
        if self.format() == DocumentFormat::Markdown {
            return Ok(self);
        }
        let mut source = String::new();
        if !self.title.is_empty() {
            source.push_str("# ");
            source.push_str(&vink_markdown_text::name::escape_title(self.title.as_str()));
            source.push_str("\n\n");
        }
        // Prevent block syntax (including indentation, ordered lists and Setext), inline
        // markup, entities, raw HTML, autolinks and a trailing backslash hard break.
        for line in self.document.source().split_inclusive(['\r', '\n']) {
            let text = line.trim_end_matches(['\r', '\n']);
            let first = text.len() - text.trim_start_matches([' ', '\t']).len();
            let end = text.trim_end_matches([' ', '\t']).len();
            for (i, c) in line.char_indices() {
                match c {
                    ' ' if first != text.len() && (i < first || i >= end) => {
                        source.push_str("&#32;")
                    }
                    '\t' if first != text.len() && (i < first || i >= end) => {
                        source.push_str("&#9;")
                    }
                    c if c.is_ascii_punctuation() => {
                        source.push('\\');
                        source.push(c);
                    }
                    _ => source.push(c),
                }
            }
        }
        let document = Document::new(DocumentFormat::Markdown, source)?;
        let result = Self::author(document, None).map_err(|_| DocumentError::InexactConversion)?;
        if result.title != self.title {
            return Err(DocumentError::InexactConversion);
        }
        Ok(result)
    }

    /// The label this content shows while its title is empty.
    pub fn label(&self) -> Label {
        Label::of(&self.document)
    }

    pub fn title(&self) -> &Title {
        &self.title
    }

    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn format(&self) -> DocumentFormat {
        self.document.format()
    }
}

fn markdown_title(source: &str) -> Result<Title, TitleAuthorityError> {
    Title::parse(&markdown::leading_h1_projection(source))
        .map_err(TitleAuthorityError::MarkdownHeading)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default(source: &str) -> Document {
        Document::new(DocumentFormat::Default, source).unwrap()
    }

    #[test]
    fn source_is_kept_byte_for_byte() {
        let authored = "  Phố cũ mưa giăng,\r\n\tmái ngói rêu.\r\n\r\n\r\n   \n\
                        Vie\u{0323}\u{0302}t ❤️‍🔥 👩🏽‍💻\n\n";
        let document = default(authored);
        assert_eq!(document.source(), authored);
        assert_eq!(document.to_data().source, authored);
        assert_eq!(Document::parse(document.to_data()).unwrap(), document);
    }

    #[test]
    fn formats_are_explicit_and_unsupported_names_are_refused() {
        for format in [DocumentFormat::Default, DocumentFormat::Markdown] {
            assert_eq!(DocumentFormat::parse(format.as_str()), Ok(format));
        }
        assert_eq!(
            DocumentFormat::parse("asciidoc"),
            Err(DocumentError::UnsupportedFormat("asciidoc".into()))
        );
        for unknown in ["", "Default", "md", "html", "plain"] {
            assert_eq!(
                DocumentFormat::parse(unknown),
                Err(DocumentError::UnsupportedFormat(unknown.into()))
            );
        }
    }

    #[test]
    fn leading_hash_does_not_make_a_default_document_markdown() {
        let document = default("# Không phải tên\n\nThân bài.");
        assert_eq!(document.format(), DocumentFormat::Default);
        let content = TitledDocument::author(document, Some("Tên riêng")).unwrap();
        assert_eq!(content.title().as_str(), "Tên riêng");
    }

    #[test]
    fn forbidden_characters_report_their_line() {
        assert_eq!(
            Document::new(DocumentFormat::Default, "một\nhai\u{0}"),
            Err(DocumentError::ForbiddenCharacter { line: 1 })
        );
        assert_eq!(
            Document::new(DocumentFormat::Markdown, "a\u{2028}b"),
            Err(DocumentError::ForbiddenCharacter { line: 0 })
        );
        assert_eq!(
            Document::new(DocumentFormat::Default, "\n\n\u{7f}"),
            Err(DocumentError::ForbiddenCharacter { line: 2 })
        );
    }

    #[test]
    fn size_limits_count_nfc_characters_without_line_breaks_and_cap_bytes() {
        let at_limit = "đ".repeat(MAX_DOCUMENT_CHARS);
        assert!(Document::new(DocumentFormat::Default, at_limit.clone()).is_ok());
        let with_breaks = format!("{at_limit}\r\n\n\n");
        assert!(Document::new(DocumentFormat::Default, with_breaks).is_ok());
        assert_eq!(
            Document::new(DocumentFormat::Default, format!("{at_limit}x")),
            Err(DocumentError::TooLong)
        );
        // 200 000 decomposed characters (two scalars each) are 200 000 characters after NFC.
        let nfd = "e\u{0302}".repeat(MAX_DOCUMENT_CHARS);
        assert!(Document::new(DocumentFormat::Default, nfd).is_ok());
        let bytes = " ".repeat(MAX_SOURCE_BYTES + 1);
        assert_eq!(
            Document::new(DocumentFormat::Default, bytes),
            Err(DocumentError::TooManyBytes)
        );
    }

    #[test]
    fn stored_shape_rejects_unknown_and_missing_fields() {
        for raw in [
            r#"{"format":"default","source":"","html":"<b>x</b>"}"#,
            r#"{"format":"default"}"#,
            r#"{"source":""}"#,
            r#"{"schema_version":1,"blocks":[]}"#,
            r#"{"format":"default","source":"","schema_version":2}"#,
        ] {
            assert!(serde_json::from_str::<DocumentData>(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn forbidden_character_reports_the_line_across_mixed_endings() {
        assert_eq!(
            validate_source("a\rb\r\nc\nd\u{2028}"),
            Err(DocumentError::ForbiddenCharacter { line: 3 })
        );
    }

    #[test]
    fn title_is_trimmed_nfc_single_line_and_bounded() {
        assert_eq!(Title::parse("  Mưa  ").unwrap().as_str(), "Mưa");
        assert_eq!(
            Title::parse("Vie\u{0323}\u{0302}t").unwrap().as_str(),
            "Việt"
        );
        assert!(Title::parse("").unwrap().is_empty());
        assert_eq!(Title::parse("a\nb"), Err(TitleError::ForbiddenCharacter));
        assert_eq!(Title::parse("a\tb"), Err(TitleError::ForbiddenCharacter));
        let at_limit = "Đ".repeat(MAX_TITLE_CHARS);
        assert_eq!(Title::parse(&at_limit).unwrap().as_str(), at_limit);
        assert_eq!(
            Title::parse(&"ơ".repeat(MAX_TITLE_CHARS + 1)),
            Err(TitleError::TooLong)
        );
        assert_ne!(Title::parse("Đ").unwrap(), Title::parse("đ").unwrap());
    }

    #[test]
    fn labels_follow_the_format_and_name_untitled_lists() {
        let literal = default("# Không phải đề mục. Sau.");
        assert_eq!(Label::of(&literal).as_str(), "# Không phải đề mục.");
        let markdown = Document::new(DocumentFormat::Markdown, "## Bến cũ\n\nNước.").unwrap();
        assert_eq!(Label::of(&markdown).as_str(), "Bến cũ");
        let empty = Label::of(&Document::empty(DocumentFormat::Markdown));
        assert!(empty.is_empty());

        let untitled = Title::parse("").unwrap();
        let named = Title::parse("Bếp chiều").unwrap();
        let label = Label::parse_stored("Mẹ về.").unwrap();
        assert_eq!(display_name(&named, Some(&label)), "Bếp chiều");
        assert_eq!(display_name(&untitled, Some(&label)), "Mẹ về.");
        assert_eq!(display_name(&untitled, Some(&empty)), UNTITLED_DRAFT);
        assert_eq!(display_name(&untitled, None), UNTITLED_DRAFT);

        for drift in [" Mẹ", "Mẹ\tvề", "Vie\u{0323}\u{0302}t", "a\nb"] {
            assert_eq!(
                Label::parse_stored(drift),
                Err(LabelError::NotCanonical),
                "{drift:?}"
            );
        }
        assert_eq!(
            Label::parse_stored(&"ệ".repeat(LABEL_MAX_GRAPHEMES + 1)),
            Err(LabelError::TooLong)
        );
        assert!(Label::parse_stored(&"ệ".repeat(LABEL_MAX_GRAPHEMES)).is_ok());
    }

    #[test]
    fn title_authority_follows_the_format() {
        let body = default("Thân bài.");
        assert_eq!(
            TitledDocument::author(body.clone(), None),
            Err(TitleAuthorityError::MissingTitle)
        );
        let untitled = TitledDocument::author(body, Some("  ")).unwrap();
        assert!(untitled.title().is_empty());

        // #1106: an H1 after an opening paragraph is a heading, not the title.
        let markdown = Document::new(DocumentFormat::Markdown, "Thân.\n\n# Tên\n\n# Sau").unwrap();
        let content = TitledDocument::author(markdown.clone(), None).unwrap();
        assert!(content.title().is_empty());
        assert_eq!(content.label().as_str(), "Thân.");
        assert_eq!(content.document().source(), "Thân.\n\n# Tên\n\n# Sau");
        let leading = Document::new(DocumentFormat::Markdown, "# Tên\n\n# Sau").unwrap();
        let content = TitledDocument::author(leading, None).unwrap();
        assert_eq!(content.title().as_str(), "Tên");
        assert_eq!(
            TitledDocument::author(markdown.clone(), Some("")),
            Err(TitleAuthorityError::TitleNotWritable)
        );
        let long = Document::new(
            DocumentFormat::Markdown,
            format!("# {}", "ơ".repeat(MAX_TITLE_CHARS + 1)),
        )
        .unwrap();
        assert_eq!(
            TitledDocument::author(long, None),
            Err(TitleAuthorityError::MarkdownHeading(TitleError::TooLong))
        );
    }

    #[test]
    fn stored_titles_must_match_their_authority() {
        let markdown = Document::new(DocumentFormat::Markdown, "# Mưa").unwrap();
        assert!(TitledDocument::from_stored(markdown.clone(), "Mưa").is_ok());
        assert_eq!(
            TitledDocument::from_stored(markdown.clone(), "Nắng"),
            Err(TitleAuthorityError::StoredTitleMismatch)
        );
        assert_eq!(
            TitledDocument::from_stored(markdown, ""),
            Err(TitleAuthorityError::StoredTitleMismatch)
        );
        // r2 rows keep their first-H1 title; the r3 projection of the same source also reads.
        let late = Document::new(DocumentFormat::Markdown, "Lời.\n\n> # Tên\n\n# Sau").unwrap();
        assert_eq!(
            TitledDocument::from_stored(late.clone(), "Tên")
                .unwrap()
                .title()
                .as_str(),
            "Tên"
        );
        assert!(TitledDocument::from_stored(late.clone(), "").is_ok());
        assert_eq!(
            TitledDocument::from_stored(late, "Sau"),
            Err(TitleAuthorityError::StoredTitleMismatch)
        );
        // A stored default title is already canonical; an untrimmed column is drift.
        assert_eq!(
            TitledDocument::from_stored(default("x"), " Mưa"),
            Err(TitleAuthorityError::StoredTitleMismatch)
        );
        assert_eq!(
            TitledDocument::from_stored(default("# Mưa"), "Tên riêng")
                .unwrap()
                .title()
                .as_str(),
            "Tên riêng"
        );
    }
}
