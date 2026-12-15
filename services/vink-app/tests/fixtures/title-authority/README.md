# Corpus title authority — #263, #1106

[Quy tắc và hiện trạng](../../../../../docs/domains/writing/title-authority.md). Dữ liệu kiểm thử
cho document canonical `{format, source}` (#255); không phải payload API.

- `default.json`: 12 ca định dạng `default`. Tên riêng là authority; `#`, Setext, blockquote/list
  trong thân vẫn là chữ; tên rỗng, NFC/NFD/emoji, markup literal trong tên, 200/201 ký tự
  precomposed, 200 ký tự nhập NFD (giới hạn tính sau NFC), newline bị từ chối, và một ca source có
  CRLF/dòng trống/dòng chỉ khoảng trắng/NFD được lưu nguyên văn. `expected_hash` của
  `explicit-over-atx` được dựng độc lập bằng Python `hashlib`/`struct.pack('>Q', …)` theo encoding
  `vink-document-content`. Ca có `nfd` trong `id` phải giữ input chưa NFC.
  Thực thi: `application::tests::title_authority::default_title_authority_corpus`.
- `markdown.json`: 30 ca định dạng `markdown`: không/rỗng/nhiều/xóa H1, ATX/Setext, nested,
  fence/escape/HTML, inline/entity, Unicode/emoji/CRLF và 200/201 ký tự. `expected_projection` là
  nhân chứng r2 (H1 đầu tiên ở bất kỳ đâu) và `expected_title` là tên theo #1106 (H1 là khối đầu
  cấp ngoài cùng), đều sau trim + NFC, trước kết luận validation; `expected_validation_error` nêu
  lỗi, không cho truncate. Chuỗi rỗng không phải placeholder. Thực thi:
  `domain::document::markdown::tests::markdown_title_corpus` (cả hai parser, đọc lại hai tên đã lưu)
  và `application::tests::title_authority::markdown_title_authority_corpus` (save → store → revision).
- `names.json` (#1106): 29 ca `{format, source}` → tên và nhãn tự suy: bảng ví dụ của EPIC, H1 rỗng,
  trích dẫn/danh sách, hashtag, `\#`, mã, khối chỉ có markup, link, số thập phân, viết tắt, ngoặc
  đóng, NFD/emoji, 63/64/65 grapheme, biên từ, tên dài không bị cắt và văn bản Mặc định. Ca `nfd`
  phải giữ input chưa NFC. Thực thi: `domain::document::markdown::tests::names_corpus`.
- `rename.json` (#1106): 16 ca `set`/`drop` trên nguồn Markdown: chèn hoặc viết lại H1 mở đầu,
  escape, giữ CRLF, giữ định dạng khi tên không đổi, bỏ tên và cờ `expected_promotes_next_h1`.
  Thực thi: `domain::document::markdown::tests::rename_corpus`.

Editor Markdown (#256) và Reader (#264) phải chạy cùng `markdown.json` cho parser của mình
(differential) trước khi hiển thị title hoặc render Markdown. Từ PR 2 của #1106, Editor dùng
`expected_title`, `names.json` và `rename.json` cho tên, nhãn và lệnh đổi tên.
