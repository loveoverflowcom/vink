//! Synthetic, seeded corpus shared by the pure regression and the opt-in PG/browser probe.
use unicode_normalization::UnicodeNormalization;
use vink_app::domain::document::DocumentData;

pub const SEED: u64 = 229;
pub const SHAPES: [&str; 7] = [
    "ascii_repeat",
    "vi_nfc",
    "vi_nfd",
    "emoji",
    "poem_tabs",
    "tiny_blocks",
    "escaping",
];

pub fn corpus(shape: &str, scalars: usize) -> DocumentData {
    let alphabet: Vec<char> = match shape {
        "ascii_repeat" => "a",
        "emoji" => "😀🙂🌧🌿🌙🖋📚🎶",
        "escaping" => "a\"\\\t<&>",
        "tiny_blocks" => "abcdefghijklmnop",
        _ => "aăâbcdđeêghiklmnoôơpqrstuưvxyáàảãạắằẳẵặấầẩẫậéèẻẽẹếềểễệíìỉĩịóòỏõọốồổỗộớờởỡợúùủũụứừửữựýỳỷỹỵ",
    }.chars().collect();
    let mut state = SEED;
    let chars: Vec<char> = (0..scalars)
        .map(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            alphabet[((state >> 32) as usize) % alphabet.len()]
        })
        .collect();
    let lines: Vec<String> = if shape == "poem_tabs" {
        chars
            .chunks(64)
            .map(|chunk| {
                let mut s: String = chunk.iter().collect();
                // Indentation counts toward the same scalar budget, and a one-char tail stays valid.
                if chunk.len() > 1 {
                    s.replace_range(..s.chars().next().unwrap().len_utf8(), "\t");
                }
                s
            })
            .collect()
    } else if shape == "tiny_blocks" {
        chars.iter().map(char::to_string).collect()
    } else {
        vec![chars.iter().collect()]
    };
    let block_lines = if shape == "poem_tabs" { 4 } else { 1 };
    // Lines joined by `\n`, stanzas/paragraphs separated by one blank line; the default format
    // keeps every byte, so `vi_nfd` stays decomposed.
    let source = lines
        .chunks(block_lines)
        .map(|lines| {
            lines
                .iter()
                .map(|s| {
                    if shape == "vi_nfd" {
                        s.nfd().collect()
                    } else {
                        s.clone()
                    }
                })
                .collect::<Vec<String>>()
                .join("\n")
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    DocumentData {
        format: "default".into(),
        source,
    }
}

/// Replace one NFC-counted corpus character, including its Vietnamese combining marks, without
/// changing line boundaries or the NFC content length. All corpus starters have combining class
/// zero; replacing only a raw NFD starter could leave orphan marks and exceed the 200k limit.
pub fn edit(data: &mut DocumentData, at: usize) {
    let (start, c) = data
        .source
        .char_indices()
        .filter(|(_, c)| {
            *c != '\n' && unicode_normalization::char::canonical_combining_class(*c) == 0
        })
        .nth(at)
        .expect("edit outside corpus");
    let end = data.source[start + c.len_utf8()..]
        .char_indices()
        .find(|(_, c)| unicode_normalization::char::canonical_combining_class(*c) == 0)
        .map_or(data.source.len(), |(offset, _)| {
            start + c.len_utf8() + offset
        });
    data.source
        .replace_range(start..end, if c == 'Z' { "Y" } else { "Z" });
}

/// Representative ordinary reading fixtures + structured boundary probe for #274.
/// Synthetic Vietnamese literary prose/poetry/Markdown only; no production or user text.
#[allow(dead_code)]
pub fn ordinary_fixture(case: &str) -> (String, DocumentData) {
    match case {
        "ordinary_poem" => {
            let stanzas: Vec<String> = (1..=20)
                .map(|i| {
                    format!(
                        "Khổ {i:02}: Phố cũ mưa giăng sợi mỏng qua hiên,\n  Bóng đèn vàng rơi trên bậc đá rêu xanh.\n\tTiếng gió về ngang mái ngói cuối thu,\n  Vie\u{0323}\u{0302}t Nam trong nỗi nhớ yên bình 🌧️🌿."
                    )
                })
                .collect();
            (
                "[Mẫu #274] Thơ thường 20 khổ".into(),
                DocumentData {
                    format: "default".into(),
                    source: stanzas.join("\n\n"),
                },
            )
        }
        "ordinary_essay" => {
            let paragraphs: Vec<String> = (1..=80)
                .map(|i| {
                    format!(
                        "Đoạn {i:03}: Mùa thu đi qua dãy nhà tập thể cũ mang theo mùi nắng hanh và hương cốm mới. Người đọc chậm rãi lần theo từng dòng chữ tiếng Việt chuẩn NFC cùng vài cụm NFD như Vie\u{0323}\u{0302}t Nam, dấu ngoặc <nhấn> & \"trích\" và biểu tượng 🖋️📚 để bảo đảm văn bản giữ nguyên vẹn từng ký tự khi đi qua SSR và hydration."
                    )
                })
                .collect();
            (
                "[Mẫu #274] Tản văn thường 80 đoạn".into(),
                DocumentData {
                    format: "default".into(),
                    source: paragraphs.join("\n\n"),
                },
            )
        }
        "ordinary_long_story" => {
            let paragraphs: Vec<String> = (1..=400)
                .map(|i| {
                    format!(
                        "Đoạn {i:03}: Trời về chiều, con đường ven sông thưa dần bước chân người đi chợ sớm. Chiếc bàn gỗ bên cửa sổ vẫn giữ nguyên xấp giấy cũ, cây bút mực xanh và tách trà đã nguội từ lúc nào. — Anh còn nhớ chuyến đò năm ấy không? — Có chứ, nước lớn ngập nửa bậc thềm bến vắng."
                    )
                })
                .collect();
            (
                "[Mẫu #274] Truyện dài thường 400 đoạn".into(),
                DocumentData {
                    format: "default".into(),
                    source: paragraphs.join("\n\n"),
                },
            )
        }
        "ordinary_markdown" => {
            let mut sections = vec![
                "# [Mẫu #274] Bài Markdown thường".to_owned(),
                "Đoạn mở đầu có **chữ đậm**, *chữ nghiêng*, `mã nội tuyến` và [liên kết nội bộ](/). Thẻ thô <script>alert(1)</script> luôn là chữ thường.".to_owned(),
                "## Mục thứ hai: Thơ và trích dẫn".to_owned(),
                "Mưa rơi trên mái ngói  \nGiọt nối giọt qua thềm\n  Một dòng thụt nhẹ vẫn giữ nguyên.\n\n> Trích dẫn nhiều dòng tiếng Việt NFC & Vie\u{0323}\u{0302}t NFD 🌧️.".to_owned(),
                "### Danh sách và đoạn mã".to_owned(),
                "- Mục đầu tiên\n- Mục thứ hai có emoji 👩‍👩‍👧‍👦\n\n1. Bước một\n2. Bước hai".to_owned(),
                "```text\nlet line = \"giữ nguyên khoảng trắng và <tag>\";\n```".to_owned(),
            ];
            for i in 1..=32 {
                sections.push(format!(
                    "Đoạn Markdown {i:02}: Nội dung mẫu để kiểm tra hồi quy định dạng Markdown trong Reader công khai, không làm lệch tiêu đề H1 hoặc anchor #muc-2."
                ));
            }
            (
                "[Mẫu #274] Bài Markdown thường".into(),
                DocumentData {
                    format: "markdown".into(),
                    source: sections.join("\n\n"),
                },
            )
        }
        "boundary_probe" => {
            // 320 paragraphs (> typical chunk size) with deterministic markers across boundaries,
            // poetry with tabs/spaces, NFC & NFD Vietnamese, emoji ZWJ sequences, and HTML chars.
            let mut blocks = Vec::with_capacity(320);
            blocks.push("PROBE_START_0001: Mở đầu bài kiểm ranh giới với tiếng Việt NFC, Vie\u{0323}\u{0302}t NFD, emoji 👩‍👩‍👧‍👦❤️‍🔥🇻🇳 và ký tự <script>&\"'.</script>.".to_owned());
            blocks.push("Khổ thơ đầu:\n  Dòng hai thụt hai dấu cách,\n\tDòng ba thụt một tab,\n    Dòng bốn giữ nguyên ký tự đặc biệt <a & b>.".to_owned());
            for i in 3..=318 {
                if i % 50 == 0 {
                    blocks.push(format!(
                        "PROBE_MARK_{i:04}: Dòng đánh dấu ranh giới thứ {i} với thơ:\n  Mưa rơi bên cửa,\n\tGió qua hiên nhà 🌧️."
                    ));
                } else {
                    blocks.push(format!(
                        "PROBE_BLOCK_{i:04}: Đoạn văn bản tiếng Việt số {i} dùng để kiểm chọn chữ xuyên đoạn, sao chép, tìm kiếm trên trang và cuộn."
                    ));
                }
            }
            blocks
                .push("PROBE_PRE_END_0319: Đoạn kế cuối trước điểm kết thúc ranh giới.".to_owned());
            blocks
                .push("PROBE_END_0320: Kết thúc trọn vẹn bài kiểm ranh giới 320 đoạn.".to_owned());
            (
                "[Mẫu #274] Kiểm ranh giới đọc bản địa".into(),
                DocumentData {
                    format: "default".into(),
                    source: blocks.join("\n\n"),
                },
            )
        }
        other => panic!("unknown ordinary fixture: {other}"),
    }
}
