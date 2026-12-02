//! Run without a database: `cargo test -p vink-app --test document_budget`.
#[path = "support/document_budget.rs"]
mod corpus;

use unicode_normalization::UnicodeNormalization;
use vink_app::domain::document::{
    Document, DocumentError, MAX_DOCUMENT_CHARS, MAX_SOURCE_BYTES, TitledDocument,
};
use vink_app::domain::revision::ContentHash;

const TITLE: &str = "[Mẫu #229] Ngân sách văn bản";

#[test]
fn corpus_edits_replace_a_decomposed_character_without_touching_surrounding_source() {
    let mut data = vink_app::domain::document::DocumentData {
        format: "default".into(),
        source: "a\n e\u{0302}\u{0301}\n\nb".into(),
    };
    corpus::edit(&mut data, 2);
    assert_eq!(data.source, "a\n Z\n\nb");
    corpus::edit(&mut data, 2);
    assert_eq!(data.source, "a\n Y\n\nb");
}

fn titled(document: Document) -> TitledDocument {
    TitledDocument::author(document, Some(TITLE)).unwrap()
}

#[test]
fn long_document_corpus_uses_real_validator_serializer_and_canonical_hash() {
    for size in [30_000, 100_000, 200_000] {
        for shape in corpus::SHAPES {
            let data = corpus::corpus(shape, size);
            let raw = serde_json::to_vec(&data).unwrap();
            let doc = Document::parse(serde_json::from_slice(&raw).unwrap()).unwrap();
            let scalars = doc.source().nfc().filter(|c| *c != '\n').count();
            assert_eq!(scalars, size, "{shape}/{size}");
            assert!(doc.source().len() <= MAX_SOURCE_BYTES, "{shape}/{size}");
            let encoded = serde_json::to_vec(&doc.to_data()).unwrap();
            // Lossless: the stored bytes are the authored bytes, NFD included.
            assert_eq!(raw, encoded, "{shape}/{size}");
            let decoded = Document::parse(serde_json::from_slice(&encoded).unwrap()).unwrap();
            assert_eq!(doc, decoded);
            let hash = ContentHash::of(&titled(doc.clone()));
            assert_eq!(hash, ContentHash::of(&titled(decoded)));
            if shape == "vi_nfd" {
                let nfc = Document::parse(corpus::corpus("vi_nfc", size)).unwrap();
                assert_ne!(doc, nfc, "NFD source is not folded to NFC");
                assert_eq!(doc.source().nfc().collect::<String>(), nfc.source());
            }
            for at in [0, size / 2, size - 1] {
                let mut changed = doc.to_data();
                corpus::edit(&mut changed, at);
                let changed = Document::parse(changed).unwrap();
                assert_ne!(hash, ContentHash::of(&titled(changed)));
            }
        }
    }
}

#[test]
fn long_document_scalar_boundaries_do_not_become_json_or_cache_limits() {
    for size in [
        MAX_DOCUMENT_CHARS - 1,
        MAX_DOCUMENT_CHARS,
        MAX_DOCUMENT_CHARS + 1,
    ] {
        for shape in ["vi_nfd", "emoji", "tiny_blocks"] {
            let raw = corpus::corpus(shape, size);
            let result = Document::parse(raw);
            if size > MAX_DOCUMENT_CHARS {
                assert_eq!(result, Err(DocumentError::TooLong));
            } else {
                assert!(result.is_ok(), "{shape}/{size}");
            }
        }
    }
    // 200 000 one-character paragraphs: the line breaks are not counted but are kept and sent.
    let tiny = Document::parse(corpus::corpus("tiny_blocks", MAX_DOCUMENT_CHARS)).unwrap();
    assert!(serde_json::to_vec(&tiny.to_data()).unwrap().len() > 900 * 1024);
    let emoji = Document::parse(corpus::corpus("emoji", MAX_DOCUMENT_CHARS)).unwrap();
    assert!(serde_json::to_vec(&emoji.to_data()).unwrap().len() > 512 * 1024);
}

#[test]
fn long_document_oversized_public_record_is_a_cache_miss_without_losing_the_snapshot() {
    use vink_web::public_persistence::{Envelope, MAX_RECORD_BYTES};
    use vink_web::public_reads::{PublicKey, Snapshot};
    let mut publication: vink_web::contract::Publication = serde_json::from_str(include_str!(
        "../contracts/http/v1/fixtures/publication.get.json"
    ))
    .unwrap();
    publication.document = serde_json::from_value(
        serde_json::to_value(corpus::corpus("emoji", MAX_DOCUMENT_CHARS)).unwrap(),
    )
    .unwrap();
    let key = PublicKey::Reader(publication.work_id.clone());
    let snapshot = Snapshot::Publication(publication.clone());
    let envelope =
        Envelope::from_origin(key.clone(), &snapshot, "https://vink.test".into(), 10_000).unwrap();
    let raw = serde_json::to_string(&envelope).unwrap();
    assert!(raw.len() > MAX_RECORD_BYTES);
    assert!(envelope.encode().is_none());
    assert!(Envelope::decode(&raw, "https://vink.test", &key).is_none());
    match envelope.snapshot() {
        Snapshot::Publication(kept) => {
            // The v1 cache retains the public snapshot without the network-only author card.
            assert!(publication.author.is_some());
            publication.author = None;
            assert_eq!(kept, publication);
        }
        _ => panic!("cache quota must not change the accepted online snapshot"),
    }
}

#[test]
fn draft_http_budget_covers_canonical_client_serialization() {
    use vink_app::domain::document::{MAX_TITLE_CHARS, Title};
    use vink_app::http::contract::{MAX_SAVE_DRAFT_BODY_BYTES, SaveDraftRequest};
    use vink_web::contract::{DocumentDto, DocumentFormatDto, SaveDraftRequest as WebSave};

    // The title is bounded after NFC; pin the maximal canonical decomposition to the
    // dependency's tables. The source has a separate raw-byte limit including CR and LF.
    let max_nfd = (0..=0x10ffff)
        .filter_map(char::from_u32)
        .map(|c| c.to_string().nfd().count())
        .max()
        .unwrap();
    assert_eq!(max_nfd, 4);
    let upper = 2 * MAX_SOURCE_BYTES + max_nfd * 6 * MAX_TITLE_CHARS + 128;
    assert_eq!(upper, 4_199_232);
    assert!(upper <= MAX_SAVE_DRAFT_BODY_BYTES);
    let title: String = "\u{1f82}".repeat(MAX_TITLE_CHARS).nfd().collect();
    assert!(Title::parse(&title).is_ok());
    for (format, source, title) in [
        (
            DocumentFormatDto::Default,
            "\r\n".repeat(MAX_SOURCE_BYTES / 2),
            Some(title),
        ),
        (
            DocumentFormatDto::Default,
            "\"\\\t".repeat(MAX_DOCUMENT_CHARS / 3),
            Some(String::new()),
        ),
        (
            DocumentFormatDto::Default,
            "\u{1f82}".repeat(MAX_DOCUMENT_CHARS).nfd().collect(),
            Some("Tên".into()),
        ),
        (
            DocumentFormatDto::Markdown,
            format!(
                "# 🧑\r\n{}",
                "\n".repeat(MAX_SOURCE_BYTES - "# 🧑\r\n".len())
            ),
            None,
        ),
    ] {
        let web = WebSave {
            expected_version: i64::MAX,
            title,
            document: DocumentDto { format, source },
        };
        let encoded = serde_json::to_vec(&web).unwrap();
        assert!(encoded.len() <= upper);
        let fields: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(fields.get("title").is_some(), web.title.is_some());
        let app: SaveDraftRequest = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(app.expected_version, i64::MAX);
        assert_eq!(app.title, web.title);
        assert_eq!(app.document.source, web.document.source);
        TitledDocument::author(Document::parse(app.document).unwrap(), app.title.as_deref())
            .unwrap();
    }
}
