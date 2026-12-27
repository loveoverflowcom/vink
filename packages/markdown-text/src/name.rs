//! Names of a work (#1106): the label inferred while the author has not named the work, and the
//! two explicit title edits on Markdown source (set a title, drop it).
//!
//! The label is a display and search projection, never a title. It never enters the source, the
//! content hash, history or the title of a submitted revision. It reads only the document's own
//! blocks in reading order and never scans ahead for a later heading:
//! - skip blocks without visible text or with markup only (rules, empty quotes, raw HTML, images);
//! - an opening heading (any level) gives its visible text;
//! - a paragraph or code block the author broke into lines gives its first line with text, whole;
//! - a one-line paragraph gives its first sentence, or the whole line without a sentence end.
//!
//! Link labels stay, link destinations, autolinks and image sources do not. The result is NFC,
//! has its whitespace collapsed and is at most [`LABEL_MAX_GRAPHEMES`] grapheme clusters
//! (one “…” included only when that candidate itself was cut).

use std::ops::Range;

use pulldown_cmark::LinkType;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unicode_segmentation::UnicodeSegmentation;

use super::submission::{has_visible_comment_text as visible, invisible};
use super::{Event, HeadingLevel, Tag, TagEnd, commonmark, leading_h1_projection};

/// Grapheme clusters a label may show, the ellipsis included.
pub const LABEL_MAX_GRAPHEMES: usize = 64;
/// Defensive cap in Unicode scalar values: a few clusters with many marks stay bounded too.
pub const LABEL_MAX_CHARS: usize = 256;
const ELLIPSIS: char = '…';

/// Label of a Markdown document. Empty when no block has visible text.
pub fn markdown_label(source: &str) -> String {
    first_markdown_candidate(source)
        .map(|candidate| shorten(&candidate))
        .unwrap_or_default()
}

/// A draft needs only one visible block, including a title alone. Never compare
/// against a UI placeholder: the author may have written those same words.
pub fn has_draft_text(source: &str) -> bool {
    // Ordinary prose and ATX titles cannot hide their opening letter in CommonMark.
    // Avoid parsing a whole manuscript on every keystroke in these common cases.
    let start = source.trim_start_matches([' ', '\t', '\n', '\r']);
    let text = start.strip_prefix("# ").unwrap_or(start);
    if text
        .chars()
        .next()
        .is_some_and(|c| c.is_alphabetic() && !invisible(c) && !is_combining_mark(c))
    {
        return true;
    }
    first_markdown_candidate(source).is_some()
}

#[test]
fn draft_admission_uses_visible_text_from_either_part() {
    for empty in [
        "",
        " \n\t",
        "#",
        " #  \n",
        "# ###",
        "\u{200b}",
        "<!-- tên -->",
        "- ",
        "> ",
        "***",
        "` `",
        "```\n\n```",
        "[](https://example.org)",
        "![](image.png)",
    ] {
        assert!(!has_draft_text(empty), "{empty:?}");
    }
    for valid in ["# Mưa", "Mưa", "#\n\nMưa", "# Tên\n\nThơ", "Bản nháp mới"] {
        assert!(has_draft_text(valid), "{valid:?}");
    }
}

/// Label of a literal (Mặc định) body: the same reading order, without any markup.
pub fn literal_label(text: &str) -> String {
    let mut lines = text
        .lines()
        .flat_map(|line| line.split('\r'))
        .map(str::trim)
        .skip_while(|line| !visible(line));
    let Some(first) = lines.next() else {
        return String::new();
    };
    let broken = lines.next().is_some_and(visible);
    shorten(if broken { first } else { first_sentence(first) })
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaf {
    Heading,
    Lines,
}

struct Block {
    leaf: Leaf,
    lines: Vec<String>,
}

impl Block {
    fn new(leaf: Leaf) -> Self {
        Self {
            leaf,
            lines: vec![String::new()],
        }
    }

    fn push(&mut self, text: &str) {
        for c in text.chars() {
            match c {
                '\n' => self.lines.push(String::new()),
                '\r' => {}
                c => self.lines.last_mut().expect("a block has a line").push(c),
            }
        }
    }

    fn candidate(self) -> Option<String> {
        if self.leaf == Leaf::Heading {
            let text = self.lines.join(" ");
            return visible(&text).then_some(text);
        }
        let mut lines = self
            .lines
            .iter()
            .map(|line| line.trim())
            .filter(|l| visible(l));
        let first = lines.next()?;
        Some(if lines.next().is_some() {
            first.to_owned()
        } else {
            first_sentence(first).to_owned()
        })
    }
}

fn first_markdown_candidate(source: &str) -> Option<String> {
    let mut block: Option<Block> = None;
    let mut skip = 0usize;
    for event in commonmark(source) {
        if skip != 0 {
            match event {
                Event::Start(_) => skip += 1,
                Event::End(_) => skip -= 1,
                _ => {}
            }
            continue;
        }
        let finish = match event {
            Event::Start(Tag::Heading { .. }) => Some(Leaf::Heading),
            Event::Start(Tag::Paragraph | Tag::CodeBlock(_)) => Some(Leaf::Lines),
            Event::Start(
                Tag::HtmlBlock
                | Tag::Image { .. }
                | Tag::Link {
                    link_type: LinkType::Autolink | LinkType::Email,
                    ..
                },
            ) => {
                skip = 1;
                None
            }
            Event::Start(Tag::BlockQuote(_) | Tag::List(_) | Tag::Item)
            | Event::End(
                TagEnd::Heading(_)
                | TagEnd::Paragraph
                | TagEnd::CodeBlock
                | TagEnd::Item
                | TagEnd::List(_)
                | TagEnd::BlockQuote(_),
            )
            | Event::Rule => {
                if let Some(candidate) = block.take().and_then(Block::candidate) {
                    return Some(candidate);
                }
                None
            }
            Event::Text(text) | Event::Code(text) => {
                block
                    .get_or_insert_with(|| Block::new(Leaf::Lines))
                    .push(&text);
                None
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some(block) = &mut block {
                    block.push(if block.leaf == Leaf::Heading {
                        " "
                    } else {
                        "\n"
                    });
                }
                None
            }
            _ => None,
        };
        if let Some(leaf) = finish {
            if let Some(candidate) = block.take().and_then(Block::candidate) {
                return Some(candidate);
            }
            block = Some(Block::new(leaf));
        }
    }
    block.and_then(Block::candidate)
}

fn is_terminator(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '。' | '！' | '？')
}

fn is_closer(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '”' | '’' | '»' | '›' | ')' | ']' | '}' | '）' | '」' | '』'
    )
}

/// Common abbreviations that end with a period inside a Vietnamese or English sentence.
const ABBREVIATIONS: &[&str] = &[
    "TP", "Tp", "TT", "TX", "ThS", "TS", "PGS", "GS", "BS", "KS", "CN", "NXB", "Cty", "Mr", "Mrs",
    "Ms", "Dr", "St", "Jr", "Sr", "Prof", "Th", "Tr", "tr", "vs", "No", "Vol",
];

/// A period that does not end the sentence: an abbreviation, an initial, a dotted abbreviation
/// such as `v.v.` or the number of a numbered line.
fn abbreviation_before(line: &str, period: usize) -> bool {
    let before = &line[..period];
    let token = before
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default()
        .trim_start_matches(|c: char| !c.is_alphanumeric());
    let mut chars = token.chars();
    match (chars.next(), chars.next()) {
        (None, _) => false,
        (Some(c), None) if c.is_alphabetic() => true,
        _ if token.contains('.') => true,
        _ if token.chars().all(|c| c.is_ascii_digit()) => before.trim_start() == token,
        _ => ABBREVIATIONS.contains(&token),
    }
}

/// The first sentence of one line: through its end mark and any closing quotes or brackets,
/// when more visible text follows. Decimals (`3.14`), abbreviations and initials do not end it.
fn first_sentence(line: &str) -> &str {
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if !is_terminator(c) {
            continue;
        }
        let mut marks = 1;
        while chars.next_if(|(_, c)| is_terminator(*c)).is_some() {
            marks += 1;
        }
        while chars.next_if(|(_, c)| is_closer(*c)).is_some() {}
        let Some(&(end, next)) = chars.peek() else {
            return line;
        };
        if !next.is_whitespace() || (c == '.' && marks == 1 && abbreviation_before(line, at)) {
            continue;
        }
        return if visible(&line[end..]) {
            &line[..end]
        } else {
            line
        };
    }
    line
}

/// NFC, whitespace collapsed, at most [`LABEL_MAX_GRAPHEMES`] clusters and [`LABEL_MAX_CHARS`]
/// scalars. A cut prefers the last word boundary when it keeps at least half of the room and ends
/// with exactly one “…”.
fn shorten(candidate: &str) -> String {
    // Markdown entities can decode to controls even though the raw source is valid.
    let normalized: String = candidate
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .nfc()
        .collect();
    let text = normalized.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.graphemes(true).count() <= LABEL_MAX_GRAPHEMES
        && text.chars().count() <= LABEL_MAX_CHARS
    {
        return text;
    }
    let room = LABEL_MAX_GRAPHEMES - 1;
    let (mut kept, mut scalars, mut end, mut space) = (0, 0, 0, None);
    for grapheme in text.graphemes(true) {
        let width = grapheme.chars().count();
        if kept == room || scalars + width > LABEL_MAX_CHARS - 1 {
            break;
        }
        if grapheme == " " {
            space = Some((end, kept));
        }
        kept += 1;
        scalars += width;
        end += grapheme.len();
    }
    if !text[end..].starts_with(' ')
        && let Some((at, before)) = space
        && before >= room / 2
    {
        end = at;
    }
    let cut = text[..end].trim_end_matches(|c: char| {
        c.is_whitespace() || matches!(c, ',' | ';' | ':' | '-' | '–' | '—')
    });
    if cut.ends_with(ELLIPSIS) || cut.ends_with("...") {
        cut.to_owned()
    } else {
        format!("{cut}{ELLIPSIS}")
    }
}

/// Byte range of the leading H1, from the start of its first line to the end of its last line
/// (line ending excluded).
fn leading_h1_lines(source: &str) -> Option<Range<usize>> {
    let (event, range) = commonmark(source).into_offset_iter().next()?;
    if !matches!(
        event,
        Event::Start(Tag::Heading {
            level: HeadingLevel::H1,
            ..
        })
    ) {
        return None;
    }
    let start = source[..range.start]
        .rfind(['\n', '\r'])
        .map_or(0, |at| at + 1);
    let end = source[..range.end].trim_end_matches(['\n', '\r']).len();
    Some(start..end)
}

/// ATX content that reads back as exactly `title`: every character that could open inline markup,
/// an entity or a closing `#` sequence is escaped.
pub fn escape_title(title: &str) -> String {
    let mut escaped = String::with_capacity(title.len() + 8);
    for c in title.chars() {
        if matches!(
            c,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '#' | '!'
        ) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

fn same_title(a: &str, b: &str) -> bool {
    a.trim().nfc().eq(b.trim().nfc())
}

/// Makes `title` (already a valid, non-empty `Title`) the work's title: rewrites the leading H1
/// as one ATX line or inserts one before the first block. Every byte outside that heading is
/// kept, including a body line that reads the same as the title. When the leading H1 already
/// reads `title`, the source is returned unchanged so its inline formatting survives.
pub fn set_markdown_title(source: &str, title: &str) -> String {
    let heading = format!("# {}", escape_title(title.trim()));
    match leading_h1_lines(source) {
        Some(_) if same_title(&leading_h1_projection(source), title) => source.to_owned(),
        Some(range) => format!(
            "{}{heading}{}",
            &source[..range.start],
            &source[range.end..]
        ),
        None => {
            let eol = if source.contains("\r\n") {
                "\r\n"
            } else {
                "\n"
            };
            format!("{heading}{eol}{eol}{source}")
        }
    }
}

/// The source after the author explicitly drops the title ("Dùng lại tên tự suy").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedTitle {
    pub source: String,
    /// The block that now opens the document is an H1 with text, so it would become the title.
    /// The caller must warn and let the author cancel before saving.
    pub promotes_next_h1: bool,
}

/// Removes the leading H1 and the blank lines right after it; nothing else changes. `None` when
/// the document does not open with an H1.
pub fn drop_markdown_title(source: &str) -> Option<DroppedTitle> {
    let range = leading_h1_lines(source)?;
    let mut rest = &source[range.end..];
    rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix(['\n', '\r']))
        .unwrap_or(rest);
    while let Some(line_end) = rest.find(['\n', '\r'])
        && rest[..line_end].trim_matches([' ', '\t', '\r']).is_empty()
    {
        let line = &rest[line_end..];
        rest = line.strip_prefix("\r\n").unwrap_or(&line[1..]);
    }
    if rest.trim_matches([' ', '\t', '\r', '\n']).is_empty() {
        rest = "";
    }
    let source = format!("{}{rest}", &source[..range.start]);
    let promotes_next_h1 = visible(&leading_h1_projection(&source));
    Some(DroppedTitle {
        source,
        promotes_next_h1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(source: &str) -> String {
        markdown_label(source)
    }

    #[test]
    fn labels_and_title_edits_preserve_line_boundaries() {
        for eol in ["\n", "\r\n", "\r"] {
            let poem = format!("Mẹ về. Căn nhà.{eol}Dòng hai");
            assert_eq!(literal_label(&poem), "Mẹ về. Căn nhà.");
            let titled = format!("# Tên{eol}  {eol}{poem}");
            assert_eq!(drop_markdown_title(&titled).unwrap().source, poem);
        }
        assert_eq!(label("Mẹ&#x01;về."), "Mẹ về.");
    }

    #[test]
    fn issue_table_examples() {
        assert_eq!(label(""), "");
        assert_eq!(label(" \n\t\n"), "");
        assert_eq!(label("# Bếp chiều\n\nCon về"), "Bếp chiều");
        assert_eq!(
            label("Con về khi bếp đã nguội\nMẹ ngồi hong lại chiều đông"),
            "Con về khi bếp đã nguội"
        );
        assert_eq!(label("Mẹ về. Căn nhà lại sáng."), "Mẹ về.");
        assert_eq!(label("Tôi trở về.\n\n# Chương 1\n\nx"), "Tôi trở về.");
        assert_eq!(label("## Bến cũ\n\nNước lớn."), "Bến cũ");
        assert_eq!(label("# Không đề"), "Không đề");
    }

    #[test]
    fn reading_order_skips_markup_only_blocks_and_never_scans_ahead() {
        assert_eq!(
            label("---\n\n> \n\n<div>x</div>\n\n![ảnh](a.jpg)\n\nMưa."),
            "Mưa."
        );
        assert_eq!(label("#\n\nĐêm.\n\n# Tên sau"), "Đêm.");
        assert_eq!(label("> Câu trích. Câu sau.\n\n# Tên"), "Câu trích.");
        assert_eq!(label("- một\n- hai"), "một");
        assert_eq!(label("```\n\nlet x = 1;\nlet y\n```"), "let x = 1;");
        assert_eq!(label("#mưa chiều nay"), "#mưa chiều nay");
        assert_eq!(label("\\# Không phải đề mục. Sau."), "# Không phải đề mục.");
        assert_eq!(label("Tên\n===\n\nThân"), "Tên");
        assert_eq!(label("Hai dòng\ntên Setext\n===\n"), "Hai dòng tên Setext");
    }

    #[test]
    fn links_keep_labels_and_drop_destinations() {
        assert_eq!(
            label("Đọc [bài thơ](https://vink.vn/a) *này* <b>nhé</b>"),
            "Đọc bài thơ này nhé"
        );
        assert_eq!(label("<https://vink.vn> Mưa"), "Mưa");
        assert_eq!(label("Xem ![hình](x.png) nhé."), "Xem nhé.");
    }

    #[test]
    fn sentences_respect_decimals_abbreviations_initials_and_closers() {
        assert_eq!(label("Giá 3.5 triệu. Rẻ."), "Giá 3.5 triệu.");
        assert_eq!(
            label("Ở TP. Hồ Chí Minh mưa. Nắng."),
            "Ở TP. Hồ Chí Minh mưa."
        );
        assert_eq!(label("Gạo, cá v.v. đều đủ. Hết."), "Gạo, cá v.v. đều đủ.");
        assert_eq!(label("Ông N. Văn kể. Rồi đi."), "Ông N. Văn kể.");
        assert_eq!(label("Mẹ nói: “Về đi.” Rồi khóc."), "Mẹ nói: “Về đi.”");
        assert_eq!(label("(Thật sao?) Ừ."), "(Thật sao?)");
        assert_eq!(label("Sao vậy?! Không."), "Sao vậy?!");
        assert_eq!(label("Một câu không dấu kết"), "Một câu không dấu kết");
        assert_eq!(label("Đêm.   "), "Đêm.");
        assert_eq!(literal_label("1. Mở đầu. Sau đó."), "1. Mở đầu.");
        assert_eq!(literal_label("Năm 2024. Tôi về."), "Năm 2024.");
    }

    #[test]
    fn literal_bodies_use_the_same_order_without_markup() {
        assert_eq!(literal_label(""), "");
        assert_eq!(literal_label("\n  \n\u{200b}\n"), "");
        assert_eq!(literal_label("# Không phải tên. Sau."), "# Không phải tên.");
        assert_eq!(
            literal_label("\n\n   Con về khi bếp đã nguội.\r\nMẹ ngồi."),
            "Con về khi bếp đã nguội."
        );
        assert_eq!(literal_label("Mẹ về. Căn nhà.\n\nKhổ hai"), "Mẹ về.");
        assert_eq!(
            literal_label("Mẹ về. Căn nhà.\nDòng hai"),
            "Mẹ về. Căn nhà."
        );
    }

    #[test]
    fn labels_are_nfc_with_collapsed_whitespace_and_keep_emoji() {
        let nfd = "Vie\u{0323}\u{0302}t\t\u{a0} Nam 👩🏽‍💻";
        assert_eq!(label(nfd), "Việt Nam 👩🏽‍💻");
        assert_eq!(literal_label(nfd), "Việt Nam 👩🏽‍💻");
    }

    fn graphemes(text: &str) -> usize {
        text.graphemes(true).count()
    }

    #[test]
    fn length_limit_counts_graphemes_and_adds_one_ellipsis_only_when_cut() {
        for n in [63, 64] {
            let exact = "ệ".repeat(n);
            assert_eq!(label(&exact), exact, "{n}");
        }
        let over = "ệ".repeat(65);
        let cut = label(&over);
        assert_eq!(graphemes(&cut), 64);
        assert!(cut.ends_with('…') && !cut.ends_with("……"));

        // NFD: 65 clusters of three scalars each still count as 65.
        let nfd = "e\u{0323}\u{0302}".repeat(65);
        assert_eq!(graphemes(&label(&nfd)), 64);
        let nfd64 = "e\u{0323}\u{0302}".repeat(64);
        assert_eq!(label(&nfd64), "ệ".repeat(64));

        let family = "👩‍👩‍👧‍👦".repeat(70);
        let cut = label(&family);
        assert!(cut.chars().count() <= LABEL_MAX_CHARS);
        assert!(cut.ends_with('…'));
    }

    #[test]
    fn cut_prefers_a_word_boundary_and_never_doubles_the_ellipsis() {
        let words = "mưa ".repeat(30);
        let cut = label(&words);
        assert!(graphemes(&cut) <= 64);
        assert!(cut.ends_with("mưa…"), "{cut}");
        let one_word = "a".repeat(100);
        assert_eq!(graphemes(&label(&one_word)), 64);
        let dotted = format!("{}… rồi thôi", "ơ ".repeat(31));
        assert!(!label(&dotted).contains("……"));
        let comma = format!("{}, {}", "a".repeat(40), "b".repeat(40));
        assert_eq!(label(&comma), format!("{}…", "a".repeat(40)));
    }

    #[test]
    fn set_title_rewrites_or_inserts_only_the_leading_heading() {
        assert_eq!(set_markdown_title("", "Mưa"), "# Mưa\n\n");
        assert_eq!(
            set_markdown_title("Mưa\nrơi", "Mưa"),
            "# Mưa\n\nMưa\nrơi",
            "a body line equal to the title is never touched"
        );
        assert_eq!(
            set_markdown_title("# Cũ #\n\nThân\n# Sau", "Mới"),
            "# Mới\n\nThân\n# Sau"
        );
        assert_eq!(set_markdown_title("Cũ\n===\nThân", "Mới"), "# Mới\nThân");
        assert_eq!(set_markdown_title("\n\n  # Cũ\n", "Mới"), "\n\n# Mới\n");
        assert_eq!(set_markdown_title("#\n\nThân", "Mới"), "# Mới\n\nThân");
        assert_eq!(
            set_markdown_title("Thân\r\nhai", "Mới"),
            "# Mới\r\n\r\nThân\r\nhai"
        );
        let styled = "# *Bếp* chiều\n\nThơ";
        assert_eq!(set_markdown_title(styled, "Bếp chiều"), styled);
        assert_eq!(
            set_markdown_title("> # Trích\n\nx", "Tên"),
            "# Tên\n\n> # Trích\n\nx"
        );
    }

    #[test]
    fn escaped_titles_read_back_exactly() {
        for title in [
            "#",
            "Tên #",
            "# Tên",
            "a*b*c _d_ `e` [f](g) ![h](i) <b>j</b> &amp; \\k",
            "Bài 1. Mở đầu",
            "- gạch",
            "> trích",
            "Vie\u{0323}\u{0302}t 👩🏽‍💻",
            "===",
            "<!-- x -->",
        ] {
            let source = set_markdown_title("Thân bài.", title);
            assert_eq!(
                leading_h1_projection(&source).nfc().collect::<String>(),
                title.trim().nfc().collect::<String>(),
                "{title:?} → {source:?}"
            );
            assert!(source.ends_with("\n\nThân bài."), "{source:?}");
        }
    }

    #[test]
    fn drop_title_removes_the_heading_and_reports_a_promoted_h1() {
        assert_eq!(drop_markdown_title("Thân\n\n# Sau"), None);
        assert_eq!(
            drop_markdown_title("# Tên\n\n\nCon về\nMẹ ngồi"),
            Some(DroppedTitle {
                source: "Con về\nMẹ ngồi".into(),
                promotes_next_h1: false,
            })
        );
        assert_eq!(
            drop_markdown_title("# Tên\n\n# Chương 1\n\nx"),
            Some(DroppedTitle {
                source: "# Chương 1\n\nx".into(),
                promotes_next_h1: true,
            })
        );
        assert_eq!(
            drop_markdown_title("# Tên\n\n## Mục\n"),
            Some(DroppedTitle {
                source: "## Mục\n".into(),
                promotes_next_h1: false,
            })
        );
        assert_eq!(
            drop_markdown_title("# Tên"),
            Some(DroppedTitle {
                source: String::new(),
                promotes_next_h1: false,
            })
        );
        let set_then_drop = drop_markdown_title(&set_markdown_title("Thơ\nhai", "Tên")).unwrap();
        assert_eq!(set_then_drop.source, "Thơ\nhai");
    }

    /// xorshift64*: enough spread for a generator, and the same documents on every run.
    struct Seeded(u64);

    impl Seeded {
        fn below(&mut self, bound: usize) -> usize {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            let drawn = self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32;
            usize::try_from(drawn).unwrap() % bound
        }

        fn text(&mut self, pieces: &[&str], most: usize) -> String {
            (0..self.below(most + 1))
                .map(|_| pieces[self.below(pieces.len())])
                .collect()
        }
    }

    /// Pieces a title may hold: `Title` already refuses line breaks and controls.
    const TITLE_PIECES: &[&str] = &[
        "Mưa",
        "me\u{302}\u{323}",
        "ỹ",
        "đ",
        " ",
        "👩‍👩‍👧",
        "🇻🇳",
        "e\u{301}\u{323}\u{302}",
        "#",
        "\\",
        "`",
        "*",
        "_",
        "[a](b)",
        "<b>",
        "&amp;",
        "!",
        "-",
        "1.",
        "=",
        "~",
        "“",
        "”",
        "…",
    ];
    const SOURCE_PIECES: &[&str] = &[
        "\n",
        "\r\n",
        "\r",
        "\n\n",
        "\t",
        "    ",
        "# ",
        "## ",
        "#",
        "===\n",
        "---\n",
        "> ",
        "- ",
        "1. ",
        "```\n",
        "`",
        "**",
        "_",
        "[a](https://a.vn)",
        "![ảnh](a.png)",
        "<div>",
        "<!-- x -->",
        "&#x01;",
        "&nbsp;",
        "\\",
        "\u{200b}",
        "\u{ad}",
        "\u{feff}",
        "\u{301}",
        ".",
        "! ",
        "v.v. ",
        "Một câu đủ dài để nhãn phải cắt ở ranh giới từ trước khi hết chỗ. ",
    ];

    /// The promises that held over 1.4 million random documents (#1365), kept on a fixed sample.
    #[test]
    fn names_keep_their_promises_on_seeded_documents() {
        let mut seeded = Seeded(0x5649_4e4b_1365);
        let pieces = [TITLE_PIECES, SOURCE_PIECES].concat();
        let (mut titled, mut dropped) = (0, 0);
        for _ in 0..12_000 {
            let source = seeded.text(&pieces, 14);
            let name = label(&source);
            assert!(
                name.graphemes(true).count() <= LABEL_MAX_GRAPHEMES,
                "{source:?}"
            );
            assert!(name.chars().count() <= LABEL_MAX_CHARS, "{source:?}");
            assert!(name.nfc().eq(name.chars()), "{source:?}");
            assert_eq!(has_draft_text(&source), !name.is_empty(), "{source:?}");

            let title = seeded.text(TITLE_PIECES, 6);
            if visible(&title) {
                titled += 1;
                let named = set_markdown_title(&source, &title);
                assert!(
                    same_title(&leading_h1_projection(&named), &title),
                    "{title:?} in {source:?}"
                );
            }

            let heading = leading_h1_lines(&source);
            let result = drop_markdown_title(&source);
            assert_eq!(heading.is_some(), result.is_some(), "{source:?}");
            if let (Some(heading), Some(result)) = (heading, result) {
                dropped += 1;
                let rest = result
                    .source
                    .strip_prefix(&source[..heading.start])
                    .expect("bytes before the title stay");
                let gap = source[heading.end..]
                    .strip_suffix(rest)
                    .expect("bytes after the title stay");
                assert!(
                    gap.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n')),
                    "{source:?}"
                );
            }
        }
        assert!(
            titled > 6_000 && dropped > 200,
            "{titled} titled, {dropped} dropped"
        );
    }
}
