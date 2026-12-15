//! The Web side of the one canonical document (`format` + exact `source`).
//!
//! The editor sends its text verbatim: no blank-line collapsing, no line-ending or Unicode
//! rewriting. Reading paragraphs out of a default document is a presentation projection only.

use std::sync::Arc;

use leptos::prelude::*;
use leptos::tachys::html::element::InnerHtmlValue;
use leptos::tachys::renderer::Rndr;
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;

use crate::contract::{DocumentDto, DocumentFormatDto};

mod markdown;
pub(crate) use markdown::render_comment;

/// The desk's text as a default document, byte for byte.
pub fn default_document(text: &str) -> DocumentDto {
    DocumentDto {
        format: DocumentFormatDto::Default,
        source: text.to_owned(),
    }
}

/// The desk's text as a Markdown document, byte for byte.
pub fn markdown_document(text: &str) -> DocumentDto {
    DocumentDto {
        format: DocumentFormatDto::Markdown,
        source: text.to_owned(),
    }
}

/// Why the desk's CodeMirror editor cannot open a document without changing it on the next save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotEditable {
    /// CodeMirror normalizes `\r\n`/`\r` to `\n`; saving would silently change line endings.
    CarriageReturn,
}

/// The desk opens a document only when saving its buffer would return the same source bytes.
pub fn desk_editable(document: &DocumentDto) -> Result<(), NotEditable> {
    if document.source.contains('\r') {
        Err(NotEditable::CarriageReturn)
    } else {
        Ok(())
    }
}

/// Result of previewing an intentional format conversion (#262).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversionPreview {
    pub target_format: DocumentFormatDto,
    pub title: String,
    pub source: String,
    pub note: String,
}

fn escape_leading_atx_hashes(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    for (idx, line) in source.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let trimmed_start = line.trim_start_matches([' ', '\t']);
        let indent_len = line.len() - trimmed_start.len();
        if indent_len <= 3 && trimmed_start.starts_with('#') {
            out.push_str(&line[..indent_len]);
            out.push('\\');
            out.push_str(trimmed_start);
        } else {
            out.push_str(line);
        }
    }
    out
}

/// Computes an explicit, lossless conversion preview between `default` and `markdown` (#262).
pub fn preview_format_conversion(
    from: DocumentFormatDto,
    to: DocumentFormatDto,
    default_title: &str,
    source: &str,
) -> ConversionPreview {
    if from == to {
        return ConversionPreview {
            target_format: to,
            title: match to {
                DocumentFormatDto::Default => default_title.trim().nfc().collect(),
                DocumentFormatDto::Markdown => markdown_leading_h1(source),
            },
            source: source.to_owned(),
            note: "Giữ nguyên định dạng hiện tại.".into(),
        };
    }
    match (from, to) {
        (DocumentFormatDto::Default, DocumentFormatDto::Markdown) => {
            let clean_title: String = default_title.trim().nfc().collect();
            let escaped = escape_leading_atx_hashes(source);
            // A plain title must remain literal, even when it contains a link, entity or closing #.
            let mut heading = String::new();
            for c in clean_title.chars() {
                if c.is_ascii_punctuation() {
                    heading.push('\\');
                }
                heading.push(c);
            }
            let next_source = if clean_title.is_empty() {
                escaped
            } else if escaped.is_empty() {
                format!("# {heading}")
            } else {
                format!("# {heading}\n\n{escaped}")
            };
            let note = if clean_title.is_empty() {
                "Giữ nguyên chữ nguồn sang Markdown; các dấu # ở đầu dòng được escape (\\#) để không đổi nghĩa."
            } else {
                "Tiêu đề riêng được đặt làm H1 đầu tiên (# …); các dấu # ở đầu dòng có sẵn được escape (\\#)."
            };
            ConversionPreview {
                target_format: DocumentFormatDto::Markdown,
                title: markdown_leading_h1(&next_source),
                source: next_source,
                note: note.into(),
            }
        }
        (DocumentFormatDto::Markdown, DocumentFormatDto::Default) => {
            let extracted: String = markdown_leading_h1(source);
            ConversionPreview {
                target_format: DocumentFormatDto::Default,
                title: extracted,
                source: source.to_owned(),
                note: "Nếu bài bắt đầu bằng H1, Vink dùng H1 đó làm tiêu đề riêng và giữ nguyên văn bản nguồn.".into(),
            }
        }
        _ => unreachable!(),
    }
}

/// The same CommonMark projection that the server materializes for this exact source.
fn markdown_leading_h1(source: &str) -> String {
    vink_markdown_text::leading_h1_projection(source)
        .trim()
        .nfc()
        .collect()
}

impl ConversionPreview {
    pub fn title_too_long(&self) -> bool {
        self.title.chars().count() > 200
    }
}

/// Paragraphs and stanzas of a default document for reading: a run of blank or whitespace-only
/// lines separates blocks, a single line break stays inside one, and indentation is kept. LF, CRLF and
/// CR each count as one break. The source itself is never changed.
pub fn paragraphs(source: &str) -> Vec<Vec<&str>> {
    let mut blocks = Vec::new();
    let mut current = Vec::new();
    for line in source.lines().flat_map(|line| line.split('\r')) {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    blocks
}

/// Above this paragraph count, switch to compact `<p>` markup (styled by
/// `.vk-document[data-format="default"] p`) grouped into `.vk-doc-chunk` containers so CSS
/// `content-visibility: auto` can skip off-screen layout/paint without dropping DOM text (#274).
const CHUNK_BLOCK_THRESHOLD: usize = 200;
/// Paragraphs per `.vk-doc-chunk` wrapper when `total_blocks > CHUNK_BLOCK_THRESHOLD`.
const CHUNK_BLOCK_SIZE: usize = 100;

/// Ephemeral reading projection. Only the source DTO is stored or cached.
pub(crate) struct ReadingDocument<'a> {
    body: ReadingBody<'a>,
}

enum ReadingBody<'a> {
    Default(&'a str),
    Markdown(markdown::Markdown),
}

fn excerpt(line: &str) -> String {
    let mut output = String::new();
    let mut remaining = 160;
    for word in line.split_whitespace() {
        let length = word.chars().take(remaining + 1).count() + usize::from(!output.is_empty());
        if length > remaining {
            break;
        }
        if !output.is_empty() {
            output.push(' ');
        }
        output.push_str(word);
        remaining -= length;
    }
    output
}

fn first_default_line(source: &str) -> Option<&str> {
    source
        .lines()
        .flat_map(|line| line.split('\r'))
        .find(|line| !line.trim().is_empty())
}

fn count_default_blocks(source: &str) -> usize {
    let mut blocks = 0usize;
    let mut in_block = false;
    for line in source.lines().flat_map(|line| line.split('\r')) {
        if line.trim().is_empty() {
            in_block = false;
        } else if !in_block {
            blocks += 1;
            in_block = true;
        }
    }
    blocks
}

fn push_escaped_text(out: &mut String, text: &str) {
    let mut last = 0;
    for (index, byte) in text.bytes().enumerate() {
        let escaped = match byte {
            b'&' => "&amp;",
            b'<' => "&lt;",
            b'>' => "&gt;",
            _ => continue,
        };
        out.push_str(&text[last..index]);
        out.push_str(escaped);
        last = index + 1;
    }
    out.push_str(&text[last..]);
}

/// Renders a canonical Default document directly into closed `<p>` tags with strict HTML
/// text escaping. Keeps the exact paragraph/stanza/line/indentation semantics of `paragraphs()`.
///
/// Ordinary documents (`<= CHUNK_BLOCK_THRESHOLD` paragraphs) emit flat `<p class="vk-block">`
/// elements with zero wrapper overhead. Larger documents group every `CHUNK_BLOCK_SIZE`
/// paragraphs inside `<div class="vk-doc-chunk">` so screen layout/paint containment can skip
/// off-screen chunks while keeping 100% of the manuscript in SSR HTML and DOM.
fn write_default_document_html(source: &str, out: &mut String) {
    let total_blocks = count_default_blocks(source);
    if total_blocks == 0 {
        return;
    }
    let chunked = total_blocks > CHUNK_BLOCK_THRESHOLD;
    let open_tag = if chunked {
        "<p>"
    } else {
        "<p class=\"vk-block\">"
    };
    let chunk_overhead = if chunked {
        total_blocks.div_ceil(CHUNK_BLOCK_SIZE) * "<div class=\"vk-doc-chunk\"></div>".len()
    } else {
        0
    };
    out.reserve(source.len() + total_blocks * (open_tag.len() + 4) + chunk_overhead);

    let mut in_block = false;
    let mut in_chunk = false;
    let mut blocks_in_chunk = 0usize;

    for line in source.lines().flat_map(|line| line.split('\r')) {
        if line.trim().is_empty() {
            if in_block {
                out.push_str("</p>");
                in_block = false;
                if chunked {
                    blocks_in_chunk += 1;
                    if blocks_in_chunk == CHUNK_BLOCK_SIZE {
                        out.push_str("</div>");
                        in_chunk = false;
                        blocks_in_chunk = 0;
                    }
                }
            }
        } else {
            if !in_block {
                if chunked && !in_chunk {
                    out.push_str("<div class=\"vk-doc-chunk\">");
                    in_chunk = true;
                }
                out.push_str(open_tag);
                in_block = true;
            } else {
                out.push('\n');
            }
            push_escaped_text(out, line);
        }
    }
    if in_block {
        out.push_str("</p>");
    }
    if in_chunk {
        out.push_str("</div>");
    }
}

fn source_fingerprint(source: &str) -> (usize, [u8; 32]) {
    let digest: [u8; 32] = Sha256::digest(source.as_bytes()).into();
    (source.len(), digest)
}

/// Static escaped HTML boundary for Default manuscripts (#274).
///
/// - SSR (`to_html`): streams closed escaped `<p>` markup directly into the response buffer
///   with zero per-paragraph hydration markers.
/// - Hydration (`FROM_SERVER = true`): skips walking/retaining per-paragraph DOM handles and
///   avoids even allocating the HTML string; retains only the container element and a 32-byte
///   fingerprint for explicit revision updates ("Xem bản mới").
/// - SPA/CSR (`build` / `rebuild`): parses the escaped HTML once via native `innerHTML` and
///   drops the temporary string immediately.
#[derive(Clone)]
struct DefaultDocumentHtml {
    source: Arc<str>,
}

impl DefaultDocumentHtml {
    fn new(source: &str) -> Self {
        Self {
            source: Arc::from(source),
        }
    }

    fn render_string(&self) -> String {
        let mut html = String::new();
        write_default_document_html(&self.source, &mut html);
        html
    }
}

impl InnerHtmlValue for DefaultDocumentHtml {
    type AsyncOutput = Self;
    type State = (leptos::tachys::renderer::types::Element, (usize, [u8; 32]));
    type Cloneable = Self;
    type CloneableOwned = Self;

    fn html_len(&self) -> usize {
        self.source.len()
    }

    fn to_html(self, buf: &mut String) {
        write_default_document_html(&self.source, buf);
    }

    fn to_template(_buf: &mut String) {}

    fn hydrate<const FROM_SERVER: bool>(
        self,
        el: &leptos::tachys::renderer::types::Element,
    ) -> Self::State {
        let fingerprint = source_fingerprint(&self.source);
        if !FROM_SERVER {
            let html = self.render_string();
            Rndr::set_inner_html(el, &html);
        }
        (el.clone(), fingerprint)
    }

    fn build(self, el: &leptos::tachys::renderer::types::Element) -> Self::State {
        let fingerprint = source_fingerprint(&self.source);
        let html = self.render_string();
        Rndr::set_inner_html(el, &html);
        (el.clone(), fingerprint)
    }

    fn rebuild(self, state: &mut Self::State) {
        let fingerprint = source_fingerprint(&self.source);
        if fingerprint != state.1 {
            let html = self.render_string();
            Rndr::set_inner_html(&state.0, &html);
            state.1 = fingerprint;
        }
    }

    fn into_cloneable(self) -> Self::Cloneable {
        self
    }

    fn into_cloneable_owned(self) -> Self::CloneableOwned {
        self
    }

    fn dry_resolve(&mut self) {}

    async fn resolve(self) -> Self::AsyncOutput {
        self
    }
}

impl<'a> ReadingDocument<'a> {
    pub(crate) fn new(document: &'a DocumentDto) -> Self {
        let body = match document.format {
            DocumentFormatDto::Default => ReadingBody::Default(&document.source),
            DocumentFormatDto::Markdown => {
                ReadingBody::Markdown(markdown::Markdown::parse(&document.source))
            }
        };
        Self { body }
    }

    /// A Markdown H1 occupies its source position. The enclosing page only supplies a
    /// separate heading for Default or for a draft that has no H1 yet.
    pub(crate) fn title_in_body(&self) -> bool {
        match &self.body {
            ReadingBody::Default(_) => false,
            ReadingBody::Markdown(markdown) => markdown.has_h1,
        }
    }

    pub(crate) fn description(&self) -> String {
        match &self.body {
            ReadingBody::Default(source) => {
                first_default_line(source).map(excerpt).unwrap_or_default()
            }
            ReadingBody::Markdown(markdown) => markdown.description(),
        }
    }

    pub(crate) fn render(self, title: &str) -> AnyView {
        match self.body {
            ReadingBody::Default(source) => {
                use leptos::tachys::html::element::InnerHtmlAttribute;
                let html = DefaultDocumentHtml::new(source);
                leptos::html::div()
                    .class("vk-document")
                    .attr("data-format", "default")
                    .inner_html(html)
                    .into_any()
            }
            ReadingBody::Markdown(markdown) => markdown.render(title),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snippet_ends_on_a_whole_word_and_preserves_vietnamese_and_emoji() {
        let word = "Việt👩‍👩‍👧‍👦";
        let prefix = "ơ".repeat(157);
        assert_eq!(excerpt(&format!("{prefix} {word}")), prefix);
        assert_eq!(excerpt(&format!("  {word}   mưa")), format!("{word} mưa"));
        assert!(
            ReadingDocument::new(&markdown_document("# Chỉ có tên"))
                .description()
                .is_empty()
        );
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn compact_comments_use_typed_nodes_and_keep_heading_text() {
        use leptos::tachys::view::RenderHtml;
        let source = "# **Mưa**\n\n> _dòng_ hai\ncuối 👩‍💻\n\n[nhãn](unsupported:example) ![ảnh](https://example.invalid/image) <sample>\n\n- thơ";
        let html = Owner::new().with(|| super::render_comment(source.into()).to_html());
        for expected in [
            "<strong>",
            "Mưa",
            "<blockquote>",
            "<em>",
            "cuối 👩‍💻",
            "nhãn",
            "ảnh",
            "&lt;sample&gt;",
            "<li>",
        ] {
            assert!(html.contains(expected), "{expected}: {html}");
        }
        for excluded in [
            "<h1",
            "muc-",
            "<img",
            "<sample>",
            "href=",
            "example.invalid",
        ] {
            assert!(!html.contains(excluded), "{excluded}: {html}");
        }
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn shared_render_corpus_uses_the_closed_commonmark_projection() {
        use leptos::tachys::view::RenderHtml;
        use serde::Deserialize;

        #[derive(Deserialize)]
        struct Case {
            id: String,
            format: DocumentFormatDto,
            source: String,
            title: String,
            first_h1: bool,
            description: String,
            html_tags: Vec<String>,
            literals: Vec<String>,
        }

        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../services/vink-app/tests/fixtures/title-authority/render.json"
        ))
        .unwrap();
        for case in cases {
            let document = DocumentDto {
                format: case.format,
                source: case.source,
            };
            let reading = ReadingDocument::new(&document);
            assert_eq!(reading.title_in_body(), case.first_h1, "{}", case.id);
            assert_eq!(reading.description(), case.description, "{}", case.id);
            if document.format == DocumentFormatDto::Markdown {
                assert_eq!(
                    // Existing Reader snapshots retain the r2 first-H1 projection.
                    vink_markdown_text::first_h1_projection(&document.source)
                        .trim()
                        .nfc()
                        .collect::<String>(),
                    case.title,
                    "{}",
                    case.id
                );
            }
            let html = Owner::new()
                .with(|| {
                    reading
                        .render(&crate::draft_list::display_title(&case.title))
                        .to_html()
                })
                .replace("<!>", "");
            for tag in &case.html_tags {
                assert!(
                    html.contains(&format!("<{tag}>")) || html.contains(&format!("<{tag} ")),
                    "{} missing {tag}: {html}",
                    case.id
                );
            }
            for text in case.literals {
                assert!(html.contains(&text), "{} missing {text}: {html}", case.id);
            }
            for tag in [
                "img",
                "script",
                "vink-inline",
                "vink-raw",
                "table",
                "del",
                "input",
            ] {
                assert!(
                    !html.contains(&format!("<{tag}")),
                    "{} unexpected {tag}",
                    case.id
                );
            }
            if case.id == "network_and_html" {
                assert_eq!(html.matches("href=").count(), 3, "{html}");
                assert!(html.contains("href=\"https://preview-network.invalid/link\""));
                assert_eq!(html.matches("src=").count(), 1, "{html}");
                assert!(html.contains("&lt;img src="));
                assert!(!html.contains("href=\"javascript:"));
                assert!(!html.contains("href=\"data:"));
                assert!(!html.contains("href=\"//"));
            }
            if case.id == "default_poetry" {
                assert_eq!(html.matches("<p ").count(), 2);
                assert!(!html.contains("<h1"));
            }
            if case.id == "empty_first_h1" {
                assert!(html.contains("Chưa đặt tên"));
            }
        }
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn markdown_projection_reaches_the_end_of_a_large_document_and_bounds_nesting() {
        use leptos::tachys::view::RenderHtml;

        let start = "# Bản dài\n\n";
        let end = "\n\n## Kết thúc";
        let source = format!(
            "{start}{}{end}",
            "ơ".repeat(200_000 - (start.chars().count() + end.chars().count()))
        );
        let document = markdown_document(&source);
        let html =
            Owner::new().with(|| ReadingDocument::new(&document).render("Bản dài").to_html());
        assert!(html.contains("id=\"muc-2\">Kết thúc"));
        assert_eq!(document.source, source);

        let source = format!("{}# Một tên\n\nPhần cuối.", "> ".repeat(48));
        let document = markdown_document(&source);
        let reading = ReadingDocument::new(&document);
        assert!(reading.title_in_body());
        let html = Owner::new().with(|| reading.render("Một tên").to_html());
        assert!(html.contains("id=\"muc-1\""));
        assert_eq!(html.matches("Một tên").count(), 1);
        assert!(!html.contains("<blockquote"));
        assert!(html.contains("Phần cuối."));
    }

    #[test]
    fn editor_text_is_sent_exactly() {
        let text = "\r\n  Tiếng Việt ❤️‍🔥 👍🏽 👩‍👩‍👧‍👦 🇻🇳 1️⃣\n\n\n   \n\tVie\u{0323}\u{0302}t\r\n";
        let document = default_document(text);
        assert_eq!(document.format, DocumentFormatDto::Default);
        assert_eq!(document.source, text);
        let wire = serde_json::to_string(&document).unwrap();
        let back: DocumentDto = serde_json::from_str(&wire).unwrap();
        assert_eq!(back, document);
    }

    #[test]
    fn paragraphs_are_a_reading_projection() {
        let source = "Phố cũ mưa giăng,\r\n  mái ngói rêu.\n\n\n \t \nĐêm nay ai thức?\n";
        assert_eq!(
            paragraphs(source),
            vec![
                vec!["Phố cũ mưa giăng,", "  mái ngói rêu."],
                vec!["Đêm nay ai thức?"],
            ]
        );
        assert_eq!(
            paragraphs("a\rb\r\rc\r\n d"),
            vec![vec!["a", "b"], vec!["c", " d"]]
        );
        assert!(paragraphs("  \n\n").is_empty());
    }

    #[test]
    fn the_desk_opens_default_and_markdown_without_carriage_returns() {
        assert_eq!(desk_editable(&default_document("  Thơ\n\n\nKhổ\t")), Ok(()));
        assert_eq!(
            desk_editable(&default_document("Một\r\nHai")),
            Err(NotEditable::CarriageReturn)
        );
        let markdown = markdown_document("# Mưa");
        assert_eq!(desk_editable(&markdown), Ok(()));
        assert_eq!(
            desk_editable(&markdown_document("# Mưa\r\nThân")),
            Err(NotEditable::CarriageReturn)
        );
    }

    #[test]
    fn conversion_preview_preserves_text_and_escapes_hashes() {
        let to_md = preview_format_conversion(
            DocumentFormatDto::Default,
            DocumentFormatDto::Markdown,
            "Tiếng mưa",
            "# Không phải tiêu đề\nĐoạn thường.",
        );
        assert_eq!(to_md.target_format, DocumentFormatDto::Markdown);
        assert_eq!(to_md.title, "Tiếng mưa");
        assert_eq!(
            to_md.source,
            "# Tiếng mưa\n\n\\# Không phải tiêu đề\nĐoạn thường."
        );

        let to_default = preview_format_conversion(
            DocumentFormatDto::Markdown,
            DocumentFormatDto::Default,
            "",
            "# Tiếng mưa\n\n## Hiên nhà\nNội dung.",
        );
        assert_eq!(to_default.target_format, DocumentFormatDto::Default);
        assert_eq!(to_default.title, "Tiếng mưa");
        assert_eq!(to_default.source, "# Tiếng mưa\n\n## Hiên nhà\nNội dung.");
    }

    #[test]
    fn conversion_uses_the_canonical_title_and_preserves_blank_source() {
        use DocumentFormatDto::{Default, Markdown};
        let title = "[mưa](url) &eacute; *gió* #";
        let converted = preview_format_conversion(Default, Markdown, title, " \n\t");
        assert_eq!(converted.title, title);
        assert!(converted.source.ends_with("\n\n \n\t"));
        assert_eq!(
            preview_format_conversion(Default, Markdown, "", "Mưa\n===").title,
            "Mưa"
        );
        assert_eq!(
            preview_format_conversion(Markdown, Default, "", "# <https://x.vn> &eacute;").title,
            "https://x.vn é"
        );
        for body in ["Lời mở.\n\n# Chương 1", "> # Trích dẫn"] {
            let preview = preview_format_conversion(Markdown, Default, "", body);
            assert!(preview.title.is_empty());
            assert_eq!(preview.source, body);
        }
        for length in [200, 201] {
            let title = "ế".repeat(length);
            assert_eq!(
                preview_format_conversion(Default, Markdown, &title, "body").title_too_long(),
                length > 200
            );
            assert_eq!(
                preview_format_conversion(Markdown, Default, "", &format!("# {title}"))
                    .title_too_long(),
                length > 200
            );
        }
    }

    #[test]
    fn unknown_formats_and_old_shapes_do_not_decode() {
        for raw in [
            r#"{"format":"asciidoc","source":"= X"}"#,
            r#"{"format":"html","source":"<b>x</b>"}"#,
            r#"{"schema_version":1,"blocks":[]}"#,
            r#"{"format":"default","source":"","schema_version":2}"#,
        ] {
            assert!(serde_json::from_str::<DocumentDto>(raw).is_err(), "{raw}");
        }
    }

    #[test]
    fn default_html_matches_paragraphs_escapes_markup_and_chunks_large_documents() {
        let poem = "Phố cũ mưa giăng,\r\n  mái ngói rêu.\n\n\tVie\u{0323}\u{0302}t 👩‍👩‍👧‍👦 <script>alert(1)</script> & \"quote\" </p><img src=x>";
        let doc = default_document(poem);
        let reading = ReadingDocument::new(&doc);
        assert_eq!(reading.description(), "Phố cũ mưa giăng,");
        assert!(!reading.title_in_body());

        let mut html = String::new();
        write_default_document_html(poem, &mut html);
        assert_eq!(
            html,
            "<p class=\"vk-block\">Phố cũ mưa giăng,\n  mái ngói rêu.</p><p class=\"vk-block\">\tVie\u{0323}\u{0302}t 👩‍👩‍👧‍👦 &lt;script&gt;alert(1)&lt;/script&gt; &amp; \"quote\" &lt;/p&gt;&lt;img src=x&gt;</p>"
        );
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<img"));
        assert!(!html.contains("vk-doc-chunk"));

        // Exact threshold boundary: 200 stays unchunked, 201 switches to chunked compact <p>.
        let at_limit = (0..CHUNK_BLOCK_THRESHOLD)
            .map(|i| format!("b{i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut at_html = String::new();
        write_default_document_html(&at_limit, &mut at_html);
        assert_eq!(
            at_html.matches("<p class=\"vk-block\">").count(),
            CHUNK_BLOCK_THRESHOLD
        );
        assert!(!at_html.contains("vk-doc-chunk"));

        let over_limit = (0..=CHUNK_BLOCK_THRESHOLD)
            .map(|i| format!("b{i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let mut over_html = String::new();
        write_default_document_html(&over_limit, &mut over_html);
        assert_eq!(over_html.matches("<p>").count(), CHUNK_BLOCK_THRESHOLD + 1);
        assert_eq!(
            over_html.matches("<div class=\"vk-doc-chunk\">").count(),
            (CHUNK_BLOCK_THRESHOLD + 1).div_ceil(CHUNK_BLOCK_SIZE)
        );
        assert_eq!(
            over_html.matches("</div>").count(),
            (CHUNK_BLOCK_THRESHOLD + 1).div_ceil(CHUNK_BLOCK_SIZE)
        );
        assert!(!over_html.contains("vk-block"));
        assert!(!over_html.contains("<!>"));

        // Empty / whitespace-only source renders empty without dangling tags.
        let mut empty = String::new();
        write_default_document_html("  \n\n\t\r\n ", &mut empty);
        assert!(empty.is_empty());
    }

    #[cfg(feature = "ssr")]
    #[test]
    fn default_ssr_renders_200k_blocks_without_hydration_markers_or_class_bloat() {
        use leptos::tachys::view::RenderHtml;

        let source = (0..200_000).map(|_| "a").collect::<Vec<_>>().join("\n\n");
        let doc = default_document(&source);
        let html = Owner::new().with(|| ReadingDocument::new(&doc).render("200k").to_html());
        assert_eq!(html.matches("<p>a</p>").count(), 200_000);
        assert_eq!(html.matches("<div class=\"vk-doc-chunk\">").count(), 2_000);
        assert_eq!(html.matches("</div>").count(), 2_001);
        assert!(!html.contains("<!>"));
        assert!(!html.contains("vk-block"));
        // 200k * 8B + 2k * 31B + outer wrapper = ~1.66 MB (down from ~5+ MB of paragraph markup).
        assert!(
            html.len() < 1_800_000,
            "unexpected html bytes: {}",
            html.len()
        );
    }
}
