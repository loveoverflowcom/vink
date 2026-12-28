# Nguồn tác phẩm · #1141

## 1. Mức triển khai

Hướng sản phẩm `PRODUCT_DIRECTION_CONFIRMED`. [r4](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml) [ACCEPTED](../../decisions/signoffs/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml) ngày 28/12/2026, giữ quy tắc tên của r3 và thay r2.
[Quy tắc tên](title-authority.md) và [LayoutSpec](format-picker-design.md).

- App (`core`, `persistence-api`) tạo phiên bản 1 có chữ cùng tác phẩm trong một giao dịch (#1189), chỉ lưu Markdown qua CAS. H1 mở đầu, nhãn và phiên bản cập nhật cùng nguồn. Không đổi hàm băm.
- CHOICE-01 B giữ dữ liệu tại chỗ vì chưa kiểm kê DB thật. Mở nháp literal chỉ tạo bản Markdown trong bộ nhớ, escape tên và thân. Chỉ PUT thành công mới thay nháp. Chụp mới dùng cùng phép chiếu. Không chuyển lại Markdown. Không cập nhật revision, kiểm duyệt, URL hoặc cache lịch sử.
- Khi chuyển không an toàn, giữ hàng gốc, kiểm tra giới hạn sau escape và tên đối chiếu trước khi cho ghi. Khôi phục từ nguồn gốc bằng bản sửa bộ chuyển rồi mở lại. Khi mất ACK, giữ buffer và đối chiếu version trước khi thử lại. Xung đột cần quyết định của tác giả.
- Web (`web`) mở trực tiếp EditorView, giữ thanh định dạng, Live Preview và mục lục. CMP (`cmp`) đọc nguồn công khai trong RAM qua ReaderDecoder, chưa có trình soạn. Chỉ giữ cách đọc Default cho dữ liệu cũ.
- Bằng chứng hiện hành và giới hạn theo SHA trong PR liên kết với [#1141](https://github.com/loveoverflowcom/vink/issues/1141). Các phép đo dưới đây thuộc phạm vi lịch sử của từng PR.

[Ảnh của tác giả · WR-08](editor-images.md) gắn vào nháp qua API của App; Editor, bản nháp và Reader Web đều dựng ảnh đã liên kết. Nhận ảnh mới mặc định tắt. Hành vi hiện alt
ở mục 2 tiếp tục áp dụng cho nguồn ngoài và bản cũ chưa có liên kết ảnh do App xác nhận.

## 2. Pipeline đọc Web

[`ReadingDocument`](../../../apps/vink-web/src/document.rs) phân nhánh bằng `format`. Mặc định
hiện chữ nguyên văn trong đoạn/khổ, giữ thụt lề và xuống dòng trong khổ. Một dải dòng trắng
phân cách hai khổ. [Renderer Markdown](../../../apps/vink-web/src/document/markdown.rs) đọc AST
CommonMark 0.31.2 lõi từ cùng [parser Rust](../../../packages/markdown-text/src/lib.rs) với title
authority. Heading, nhấn mạnh, danh sách, trích dẫn, mã, đường kẻ và liên kết dùng node Leptos
theo danh sách đóng. Soft break hiển thị xuống dòng, hard break dùng `br`. Cú pháp bảng, task,
gạch ngang và toán hiển thị theo cách CommonMark lõi đọc chúng. Khi cây vượt 24 tầng lồng,
văn bản hiện nguyên dạng và vẫn đặt title ở vị trí H1 đầu.

- H1 nguồn đầu tiên hiện title hiệu lực tại vị trí AST, với anchor `muc-N` theo thứ tự heading
  trong revision. Khi H1 là khối mở đầu, trang đọc công khai đặt nó
  [trên byline](../public-reading/design.md#đầu-bài-tiêu-đề--tác-giả--nội-dung) và giữ anchor. H1 sau vẫn là nội dung. Mặc định và nháp chưa có H1 nhận heading ngoài nội dung.
  Nháp chưa có tên hiện “Chưa đặt tên”. Reader dùng title chụp cùng source cho HTML title và
  Open Graph. Description Markdown lấy dòng chữ đầu của đoạn văn đầu có nội dung, tối đa 160
  Unicode scalar. Tìm kiếm công khai dùng title snapshot và thẻ đi cùng pointer.
- HTML thô trong thân hiện thành chữ. Ảnh hiện alt, hoặc “Ảnh” khi thiếu alt. Href chỉ dùng cho
  đường dẫn Vink bắt đầu với một dấu `/`, fragment và HTTP/HTTPS tuyệt đối có host và không có
  credential. Nhãn của URL bị từ chối vẫn đọc được. Preview và nội dung kiểm duyệt tải sau
  hydration theo quyền phiên.
- READ-01 băm byte JSON đã chọn theo quyền hiện hành, gồm format và source. HTML đi qua SSR
  riêng. Hai validator envelope Rust/JS nhận cùng shape canonical. RAM và IndexedDB lưu source DTO.
  Gate IndexedDB tiếp tục ở `false`.
- [Corpus render](../../../services/vink-app/tests/fixtures/title-authority/render.json) dùng chung giữa
  kiểm SSR, parser CodeMirror và trình duyệt. [Lane Review](../../engineering/scoped-workflows.md#scenario-web-và-setup)
  đi qua snapshot, gửi duyệt, duyệt, đổi pointer và chuyển riêng tư trên PostgreSQL scratch.

## 3. Bằng chứng #255 và #263

[PR #285](https://github.com/loveoverflowcom/vink/pull/285) ghi kết quả corpus, migration và
lưu theo version. [PR #301](https://github.com/loveoverflowcom/vink/pull/301) nối hợp đồng này
với Editor và đổi định dạng. [PR #316](https://github.com/loveoverflowcom/vink/pull/316)
kiểm đường đọc theo revision. Sau [#287](https://github.com/loveoverflowcom/vink/pull/287),
bằng chứng kết hợp gồm fixture legacy, ba mốc migration và vòng đời của document canonical.
Việc chuyển môi trường có revision cũ còn thuộc
[#255](https://github.com/loveoverflowcom/vink/issues/255).

## 4. Kiểm chứng Editor Markdown

Trên Web tại `38a6a1ba`, Chrome 158 và App/PostgreSQL 17 scratch, mở nháp Markdown
đã lưu ở version 2. Nguồn hiện đúng khi đổi caret, nhưng hai thao tác trên toolbar
cho kết quả khác với ý định của tác giả.

| Thao tác | Kết quả quan sát |
| --- | --- |
| Di chuyển caret qua H1–H6 ở 320/390/834/1024/1440 px, sáng/tối, chữ 100%/200% | 0 PUT và không tràn ngang trang trong 20 tổ hợp. Ở 100%, dấu mở H1 là 13 px, chữ là 30 px. Ở 200%, hai cỡ là 26 và 60 px. |
| Chọn lại H1 cho dòng H1 đã lưu | Một PUT gửi cùng nguồn, version tăng từ 2 lên 3. Lệnh thay prefix bằng chính nó và đánh thức autosave. |
| Chọn chữ abc bên trong mã nội dòng chứa hai dấu sao ở mỗi bên rồi nhấn B | Cả bốn dấu sao literal bị xóa. Lệnh suy ra vùng đậm từ ký tự sát hai đầu vùng chọn. |

[Issue #256](https://github.com/loveoverflowcom/vink/issues/256) giữ cách lặp, phạm vi
của từng phép kiểm và các tiêu chí cho lần sửa. [Runtime Editor](../../../apps/vink-web/editor/README.md)
chỉ tới corpus dùng chung và lane Chrome. Kết quả IME qua CDP cần được bổ sung bằng
phiên gõ Telex/VNI với bàn phím hệ điều hành và thiết bị thật.
