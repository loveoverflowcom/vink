# Tên tác phẩm theo định dạng — #263, #1106

**#1141** chỉ ghi Markdown theo [r4 đang chờ ký](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml). Tên riêng của nháp cũ trở thành H1 đã escape. Default chỉ còn là nhân chứng lịch sử.

[Issue #263](https://github.com/loveoverflowcom/vink/issues/263) sở hữu extraction/metadata của
title; [#255](https://github.com/loveoverflowcom/vink/issues/255) sở hữu document canonical
`{format, source}` và hash ([kiến trúc](document-source-format.md)). Title authority nối domain → application → PostgreSQL → HTTP API v1. Web Bàn viết soạn cả
hai format (#256) và Reader đọc bản Markdown đã duyệt ([#264](document-format-implementation.md#2-pipeline-đọc-web)).
Kiến trúc `VDR-DOCUMENT-SOURCE-FORMAT@r2` có trạng thái `ACCEPTED`. EPIC
[#1106](https://github.com/loveoverflowcom/vink/issues/1106) đề xuất `@r3` (`PENDING`, chờ chủ sản
phẩm ký đúng revision/digest) cho quy tắc tên Markdown và nhãn tự suy dưới đây; PR 1 của EPIC đã
triển khai phía App, Bàn viết và trình đọc theo hai PR sau.

## Tên tác phẩm và nhãn tự suy (#1106)

**Tên tác phẩm** là tên tác giả chủ động đặt. **Nhãn tự suy** chỉ giúp nhận diện bài chưa có tên
trong danh sách riêng và tìm kiếm. Nhãn không vào nguồn, hash, lịch sử, tên gửi kiểm duyệt hay
bằng chứng đã đặt tên.

| Nguồn mẫu | Tên | Nhãn ở Bàn viết |
| --- | --- | --- |
| Trống hoặc chỉ có khoảng trắng | rỗng | rỗng, danh sách hiện “Bản nháp mới” |
| `# Bếp chiều` rồi đến bài thơ | Bếp chiều | Bếp chiều |
| `Con về khi bếp đã nguội` ↵ `Mẹ ngồi hong lại chiều đông` | rỗng | Con về khi bếp đã nguội |
| `Mẹ về. Căn nhà lại sáng.` | rỗng | Mẹ về. |
| `Tôi trở về.` rồi mới tới `# Chương 1` | rỗng | Tôi trở về. |
| `## Bến cũ` đứng đầu, sau đó có văn bản | rỗng | Bến cũ |
| `# Không đề` | Không đề | Không đề |

- **Tên Markdown** chỉ là H1 có chữ ở **khối đầu cấp ngoài cùng** sau dòng trắng, ATX hoặc Setext
  (`leading_h1_projection`). H1 rỗng không nhảy tới H1 sau. H1 trong trích dẫn/danh sách, mã,
  HTML, `\#`, hashtag và H1 sau đoạn mở không phải tên. Khi tên khác rỗng, khối tên luôn là H1 đầu
  tiên theo thứ tự nguồn, nên kiểm thân bài, excerpt và Reader bỏ đúng một khối.
- **Nhãn** (`vink_markdown_text::name`) đọc theo thứ tự, không quét tìm heading phía sau: bỏ khối
  trống hoặc chỉ có markup (đường kẻ, trích dẫn rỗng, HTML, ảnh); đề mục mở đầu (mọi cấp) cho chữ của
  nó; đoạn hoặc khối mã có xuống dòng tác giả nhập cho dòng có chữ đầu tiên, nguyên dòng; đoạn một
  dòng cho câu đầu, hoặc cả dòng khi không có dấu kết câu. Giữ chữ link, bỏ URL đích, autolink và ảnh.
  Số thập phân, viết tắt phổ biến (`TP.`, `v.v.`, chữ cái đầu tên) không kết câu; dấu ngoặc đóng đi
  cùng câu. Mặc định dùng cùng thứ tự trên văn bản literal. Kết quả NFC, gom khoảng trắng, tối đa
  64 cụm grapheme (và 256 scalar), ưu tiên biên từ khi giữ được ít nhất nửa chỗ, chỉ thêm một “…”
  khi chính chuỗi ứng viên bị cắt. Tên thật không bị cắt theo giới hạn nhãn.
- **Lưu và truy vấn (CHOICE-01 A):** `working_drafts.label` được App ghi cùng `title` và `document`
  trong một `UPDATE … WHERE version = expected`. `desk_title_key` sinh từ tên, rồi nhãn, rồi
  “Bản nháp mới”, khớp `draft_query::name_key`; tìm, sắp xếp và cursor của `/api/v1/drafts` và
  `/api/v1/author/works` đọc cùng giá trị đã lưu, không parse bản thảo khi liệt kê. `NULL` là hàng
  lưu trước #1106: chưa biết nhãn, hiện “Bản nháp mới” cho tới lần lưu kế tiếp.
- **Đổi tên (CHOICE-02 A):** Web tải nháp có version rồi lưu lại qua đường lưu nháp hiện có, không
  thêm lệnh server. `set_markdown_title` viết lại H1 mở đầu thành một dòng ATX hoặc chèn H1 trước
  khối đầu, escape ký tự Markdown, giữ nguyên mọi byte còn lại (kể cả dòng thơ trùng tên) và trả lại
  nguồn cũ khi tên không đổi. `drop_markdown_title` (“Dùng lại tên tự suy”) chỉ bỏ H1 mở đầu cùng
  dòng trắng sau nó và báo `promotes_next_h1` để UI cảnh báo khi H1 kế tiếp sẽ thành tên.
- **Dữ liệu r2:** nháp và revision đã lưu theo quy tắc H1 đầu tiên ở bất kỳ đâu vẫn đọc được:
  `from_stored` nhận tên đã lưu nếu khớp quy tắc mới hoặc nhân chứng r2 (`first_h1_projection`).
  Hai quy tắc chỉ khác nhau khi tên lưu khớp đúng một bên, nên không có hàng mơ hồ; hash, URL và
  snapshot giữ nguyên. Lần lưu kế tiếp của nháp áp quy tắc mới mà không sửa nguồn: nháp có H1 muộn
  hoặc lồng trở thành chưa đặt tên và hiện nhãn. Đây là điểm cần chủ sản phẩm xác nhận trong `@r3`.
- **Gửi bài không tên:** chưa mở. `RevisionContent::new` và CHECK `revisions.title` vẫn đòi tên;
  kiểm thân bài đã coi mọi heading của bài chưa có tên là nội dung để PR 3 mở luồng sau khi các
  consumer đọc được snapshot không tên.
- **AsciiDoc:** vẫn `DEFERRED`. Không có quy tắc suy tên thay thế.

## Lịch sử #263 trước khi áp dụng #1141

Nguồn chốt: issue #263, lời chủ sản phẩm ngày 16/11/2026:
“Default thì cần có tên riêng và body. .md thì không”. Các quy tắc sau là
`PRODUCT_CONFIRMED`; trạng thái kiến trúc và triển khai được ghi riêng.

| Trường hợp | Authority của tên | Hệ quả |
| --- | --- | --- |
| Mặc định mới | Tên riêng | Dấu `#`, Setext hoặc HTML trong body vẫn là chữ. |
| Document v1 cũ | Tên riêng đã lưu | Không sniff Markdown khi mở/lưu. Conversion phải là ý định chủ động của tác giả. |
| Markdown được format contract nhận diện tường minh | r2: H1 đầu tiên trong AST theo thứ tự source. Đề xuất r3 (#1106): H1 là khối đầu cấp ngoài cùng | Các H1 sau là nội dung; tên gửi từ client không là authority. |
| Không có H1 mở đầu hoặc H1 mở đầu rỗng | Projection rỗng | Danh sách hiện nhãn tự suy hoặc “Bản nháp mới”; không thêm placeholder vào source, metadata hoặc dùng nó để vượt `MissingTitle`. H1 rỗng không được bỏ qua để lấy H1 sau. |
| Xóa H1 mở đầu | Tính lại từ source mới | Bài thành chưa đặt tên trừ khi khối mới đứng đầu là H1 có chữ. Không sửa source để giữ tên cũ. |
| Tên trích từ H1 đầu không hợp lệ, kể cả khi vượt 200 scalar | Lỗi validation của title | Khi lưu nháp qua API, lỗi 422 ở trường `title` nêu lý do và chỉ tới H1 đầu trong `document.source`. Bản đã lưu và version được giữ nguyên. Việc giữ buffer để tác giả sửa H1 trên Bàn viết thuộc #256. |
| AsciiDoc | `DEFERRED` | Hướng tương lai là document title trong header; không thêm parser hoặc tùy chọn dùng được. |

`Title::parse` trim, NFC, cấm ký tự điều khiển (kể cả tab) và U+2028/U+2029, giới hạn 200 Unicode
scalar values **sau** NFC (không phải byte hay grapheme). `RevisionContent::new` đòi title khác rỗng
cho mọi format: nhãn tự suy và “Bản nháp mới” chỉ là tên hiển thị của danh sách riêng
(`desk_title_key` dùng chúng làm khóa tìm và sắp xếp), không vào source, metadata hay vượt
`MissingTitle`. Gợi ý “# Tên tác phẩm” trên body Markdown trống
([#1008](https://github.com/loveoverflowcom/vink/issues/1008)) và ô tên Mặc định “Chưa đặt tên”
cũng chỉ là lớp phủ UI với cùng ràng buộc; PR 2 của #1106 thay chúng.

## Triển khai

- **Một chính sách trích:** `vink_markdown_text::leading_h1_projection` (#1106) và nhân chứng r2
  `first_h1_projection` dùng `pulldown-cmark` 0.13 với `Options::empty()` — CommonMark 0.31.2 lõi,
  không extension (không table, strikethrough, task list, heading attribute, math, footnote). ATX
  và Setext H1; code fence/indented code, HTML block (`<h1>`) và `\#` không là heading. Quy tắc mới
  chỉ đọc khối đầu tiên; nhân chứng r2 duyệt AST tới H1 đầu tiên, kể cả blockquote/list. H1 rỗng
  cho projection rỗng (không lấy H1 sau). Flatten text, code span, nhãn link, alt ảnh; entity/escape
  do parser giải mã; bỏ tag inline HTML; soft/hard break và tab thành một khoảng trắng; rồi
  `Title::parse`. Không có regex.
- **Một cặp source/title:** `TitledDocument::author` (Default cần `title`; Markdown từ chối mọi
  `title` client và lấy H1 mở đầu) và `TitledDocument::from_stored` (Markdown tính lại và cột
  `title` phải bằng quy tắc mới hoặc nhân chứng r2).
- **`CHOICE-01` chọn A** — server sinh projection; client không gửi title Markdown. Không cần payload
  tương thích (B) vì không còn phiên bản cũ phải giữ. Parser CodeMirror ở #256 chạy cùng corpus với Rust.
  Corpus #264 có thêm Setext nhiều dòng trong trích dẫn để kiểm phép chiếu title và anchor.
- **`CHOICE-02` chọn A** — cột `working_drafts.title` vật chất hóa trong cùng `UPDATE … WHERE
  version = expected` với `document`, nên danh sách/tìm kiếm (`desk_title_key`,
  `revisions.title_search_key`) đọc đúng phiên bản. Capture snapshot đọc `title` + `document` từ
  cùng dòng nháp `FOR SHARE` và kiểm lại qua `from_stored`; sửa H1 sau đó không đổi snapshot.
- **Corpus:** [`default.json`](../../../services/vink-app/tests/fixtures/title-authority/default.json)
  (12 ca, tên riêng thắng `#`/Setext/nested, NFD/emoji, 200/201, CRLF/dòng trống nguyên văn, hash
  golden) và [`markdown.json`](../../../services/vink-app/tests/fixtures/title-authority/markdown.json)
  (30 ca, `expected_projection` là oracle r2, `expected_title` là oracle #1106, chạy qua unit và
  application), [`names.json`](../../../services/vink-app/tests/fixtures/title-authority/names.json)
  (29 ca tên và nhãn, gồm bảng ví dụ, NFD, emoji, 63/64/65 grapheme, viết tắt, hashtag, Setext)
  và [`rename.json`](../../../services/vink-app/tests/fixtures/title-authority/rename.json)
  (16 ca đặt và bỏ tên, oracle chung cho Editor ở PR 2).

## Tích hợp lịch sử #263

| Owner/caller | Hiện trạng sau #255/#263 | Bằng chứng |
| --- | --- | --- |
| `domain/document.rs`, `document/markdown.rs`, `revision.rs` | Một shape; title theo format; hash gồm format + title hiệu lực + source. | Unit + corpus 30/12 ca + golden hash. |
| `application/mod.rs::save_draft` | Document validate trước, rồi `TitledDocument::author`; lỗi không chạm store. | Application tests (recording store). |
| `persistence/postgres.rs`, `publication.rs`, `discovery.rs` | Title + document cùng CAS; snapshot title từ source đã capture; đọc kiểm `from_stored` + hash. | PG `canonical_document::*`. |
| `drafts.rs`, `author_works.rs`, discovery search | Đọc cột `title`, `label` và khóa sinh sẵn — cùng phiên bản với source. | PG drafts/author works/discovery hiện có. |
| `http/contract.rs`, `contracts/http/v1/` | `title` tùy chọn theo format; response `title` là title hiệu lực, `label` là nhãn (`null` khi chưa biết). | Provider/consumer fixture tests. |
| Web `pages/desk.rs`, `draft_list.rs`, `ui/adapters.rs` | Bàn viết dùng title draft mới nhất; kiểm trước khi gửi dùng H1 mở đầu. Danh sách hiện tên, nhãn hoặc “Bản nháp mới”. Outline, ô tên Mặc định và gợi ý H1 chờ PR 2. | CodeMirror corpus và Web main. |
| Web `pages/mod.rs` | Reader lấy title từ snapshot đã công khai. Nhân sự đọc snapshot qua API được cấp quyền. H1 đầu tiên của Markdown chiếm đúng vị trí nội dung, kể cả Setext hoặc H1 trong trích dẫn. | Corpus và Web review cùng PostgreSQL scratch. |

## Lịch sử

Corpus và quy tắc của lát độc lập (PR #271, #272) tại
[`6287fbf`](https://github.com/loveoverflowcom/vink/blob/6287fbfa2817fd457f3b93e710463a7a9cc7e84f/docs/architecture/editor-title-authority.md)
ghi `legacy-v1.json` và corpus Markdown `DESIGN_PROPOSED`; sau quyết định thay thế 17/11/2026 không
còn document v1 nên corpus legacy được chuyển thành `default.json`.
