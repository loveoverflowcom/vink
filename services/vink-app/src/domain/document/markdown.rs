//! Server validation of the shared Markdown title projections: the leading-H1 rule (#1106) and the
//! r2 first-H1 witness kept for stored content.

pub use vink_markdown_text::{first_h1_projection, leading_h1_projection};

#[cfg(test)]
mod tests {
    use super::{first_h1_projection, leading_h1_projection};
    use crate::domain::document::{
        Document, DocumentFormat, Label, MAX_TITLE_CHARS, Title, TitleError, TitledDocument,
    };
    use serde::Deserialize;
    use unicode_normalization::UnicodeNormalization;
    use vink_markdown_text::name::{drop_markdown_title, set_markdown_title};

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Case {
        id: String,
        source: String,
        /// r2 witness: the first H1 anywhere in the AST.
        expected_projection: String,
        /// #1106: the H1 that is the first top-level block.
        expected_title: String,
        expected_validation_error: Option<String>,
    }

    fn nfc_trimmed(projection: &str) -> String {
        projection.trim().nfc().collect()
    }

    /// The shared corpus: each oracle was written from CommonMark 0.31.2, not from this code.
    #[test]
    fn markdown_title_corpus() {
        let cases: Vec<Case> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/title-authority/markdown.json"
        ))
        .unwrap();
        assert!(cases.len() >= 30);
        for case in cases {
            let leading = leading_h1_projection(&case.source);
            assert_eq!(nfc_trimmed(&leading), case.expected_title, "{}", case.id);
            let projected = first_h1_projection(&case.source);
            let normalized: String = projected.trim().nfc().collect();
            assert_eq!(normalized, case.expected_projection, "{}", case.id);
            if case.expected_validation_error.is_none() {
                // Both stored projections read back: r2 rows keep their title, r3 rows theirs.
                let document = Document::new(DocumentFormat::Markdown, &case.source).unwrap();
                for stored in [&case.expected_title, &case.expected_projection] {
                    let read = TitledDocument::from_stored(document.clone(), stored);
                    assert!(read.is_ok(), "{} stored {stored:?}: {read:?}", case.id);
                }
            }
            match case.expected_validation_error.as_deref() {
                None => {
                    let title = Title::parse(&projected).unwrap();
                    assert_eq!(title.as_str(), case.expected_projection, "{}", case.id);
                }
                Some("too_long") => {
                    assert_eq!(
                        Title::parse(&projected),
                        Err(TitleError::TooLong),
                        "{}",
                        case.id
                    )
                }
                Some("forbidden_character") => assert_eq!(
                    Title::parse(&projected),
                    Err(TitleError::ForbiddenCharacter),
                    "{}",
                    case.id
                ),
                Some(other) => panic!("{}: unknown expected error {other}", case.id),
            }
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct NameCase {
        id: String,
        format: String,
        source: String,
        expected_title: String,
        expected_label: String,
    }

    /// #1106 names: the authored title and the inferred label of the same source.
    #[test]
    fn names_corpus() {
        let cases: Vec<NameCase> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/title-authority/names.json"
        ))
        .unwrap();
        assert!(cases.len() >= 25);
        for case in cases {
            let format = DocumentFormat::parse(&case.format).unwrap();
            let document = Document::new(format, &case.source).unwrap();
            let title = (format == DocumentFormat::Default).then_some("");
            let content = TitledDocument::author(document.clone(), title).unwrap();
            assert_eq!(content.title().as_str(), case.expected_title, "{}", case.id);
            let label = Label::of(&document);
            assert_eq!(label.as_str(), case.expected_label, "{}", case.id);
            assert_eq!(content.label(), label, "{}", case.id);
            assert_eq!(
                Label::parse_stored(label.as_str()).as_ref(),
                Ok(&label),
                "{} is storable",
                case.id
            );
            assert_eq!(
                content.document().source(),
                case.source,
                "{} source",
                case.id
            );
        }
    }

    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct RenameCase {
        id: String,
        action: String,
        source: String,
        #[serde(default)]
        title: Option<String>,
        expected_source: Option<String>,
        #[serde(default)]
        expected_promotes_next_h1: bool,
    }

    /// Explicit title edits (#1106 CHOICE-02): the oracle for every editor that renames a work.
    #[test]
    fn rename_corpus() {
        let cases: Vec<RenameCase> = serde_json::from_str(include_str!(
            "../../../tests/fixtures/title-authority/rename.json"
        ))
        .unwrap();
        assert!(cases.len() >= 15);
        for case in cases {
            match case.action.as_str() {
                "set" => {
                    let title = Title::parse(case.title.as_deref().unwrap()).unwrap();
                    let renamed = set_markdown_title(&case.source, title.as_str());
                    assert_eq!(Some(&renamed), case.expected_source.as_ref(), "{}", case.id);
                    let document = Document::new(DocumentFormat::Markdown, renamed).unwrap();
                    let content = TitledDocument::author(document, None).unwrap();
                    assert_eq!(content.title(), &title, "{}", case.id);
                }
                "drop" => {
                    let dropped = drop_markdown_title(&case.source);
                    assert_eq!(
                        dropped.as_ref().map(|d| &d.source),
                        case.expected_source.as_ref(),
                        "{}",
                        case.id
                    );
                    assert_eq!(
                        dropped.is_some_and(|d| d.promotes_next_h1),
                        case.expected_promotes_next_h1,
                        "{}",
                        case.id
                    );
                }
                other => panic!("{}: unknown action {other}", case.id),
            }
        }
    }

    #[test]
    fn first_h1_wins_and_recalculates_after_source_changes() {
        let source = "# Một\n\n# Hai\n";
        assert_eq!(first_h1_projection(source), "Một");
        let deleted_first = source.replacen("# Một\n\n", "", 1);
        assert_eq!(first_h1_projection(&deleted_first), "Hai");
        let renamed = source.replacen("Một", "Ba", 1);
        assert_eq!(first_h1_projection(&renamed), "Ba");
        assert_eq!(first_h1_projection(""), "");
    }

    #[test]
    fn nfd_source_projects_nfc_title_and_tabs_become_spaces() {
        let nfd = "# Vie\u{0323}\u{0302}t\tNam\n";
        let title = Title::parse(&first_h1_projection(nfd)).unwrap();
        assert_eq!(title.as_str(), "Việt Nam");
        assert_ne!(nfd.nfc().collect::<String>(), nfd, "fixture stays NFD");
    }

    #[test]
    fn grapheme_and_emoji_boundaries_count_scalars_after_nfc() {
        // ZWJ family emoji: 7 scalars. 28 of them = 196 scalars + "Mưa " (4) = 200: valid.
        let family = "👩‍👩‍👧‍👦".repeat(28);
        let at_limit = format!("# Mưa {family}");
        assert_eq!(
            Title::parse(&first_h1_projection(&at_limit))
                .unwrap()
                .as_str()
                .chars()
                .count(),
            MAX_TITLE_CHARS
        );
        let over = format!("# Mưa! {family}");
        assert_eq!(
            Title::parse(&first_h1_projection(&over)),
            Err(TitleError::TooLong)
        );
    }

    #[test]
    fn a_long_document_is_parsed_only_up_to_its_first_h1() {
        let mut long = String::from("# Tên\n\n");
        for i in 0..20_000 {
            long.push_str(&format!("Đoạn {i} có *nhấn* và `mã`.\n\n"));
        }
        assert_eq!(first_h1_projection(&long), "Tên");
        let mut tail = long.replacen("# Tên\n\n", "", 1);
        tail.push_str("Tên cuối\n===\n");
        assert_eq!(first_h1_projection(&tail), "Tên cuối");
    }
}
