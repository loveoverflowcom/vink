# Tác giả đọc bản đã gửi duyệt — PUB-SUBMITTED-READ-01 (#999)

Luật đọc nội dung bất biến của một bản tác giả đã gửi kiểm duyệt, ghi ngày 10/12/2026 trong lát
[#1000](https://github.com/loveoverflowcom/vink/issues/1000) của [Epic #999](https://github.com/loveoverflowcom/vink/issues/999).
Theo QĐ-04, QĐ-05, QĐ-06 trong [VDR-AUTHOR-REVIEW-R8@r1](../../decisions/proposals/publication/VDR-AUTHOR-REVIEW-R8.r1.toml)
(`PENDING`, hướng sản phẩm theo ủy quyền ngày 10/12/2026, chưa phải signoff digest). Bố cục màn đọc
ở [LayoutSpec R8](moderation-ux-r8.md).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Hướng đã chốt theo ủy quyền; registry `PENDING` |
| Kiến trúc | Dùng owner fence và projection hiện có; không bảng, không migration |
| Triển khai | API `IMPLEMENTED` ở [#1001](https://github.com/loveoverflowcom/vink/issues/1001) (`product.publication.submitted_revision`, JSON và Protobuf). Màn Web `IMPLEMENTED` ở [#1002](https://github.com/loveoverflowcom/vink/issues/1002) và chuẩn hóa URL tại [#1123](../../architecture/canonical-urls.md): route chính tắc `/desk/{WorkId}/revisions/{RevisionId}` (URL cũ `/ban-viet/{WorkId}/ban/{RevisionId}` chuyển hướng 301) trong [submitted_revision.rs](../../../apps/vink-web/src/pages/submitted_revision.rs), caller thật của operation. Dialog Kiểm duyệt và trang exact dẫn tới màn này qua “Xem bản đã gửi” và “Xem bản này” từ [#1003](https://github.com/loveoverflowcom/vink/issues/1003); chip thẻ có vùng chạm 44px riêng trên màn này |
| Bằng chứng | API: fixture hợp đồng `publication.submitted_revision` và test PostgreSQL `tests/postgres/submitted_revision.rs`; lệnh, SHA và kết quả ghi trong PR của #1001. Màn Web: unit Web (route, trả về sau đăng nhập, bỏ phản hồi muộn, chip và dòng công khai) và fixture JSON/Protobuf phía Web; bước [Bản đã gửi](../../../apps/vink-web/e2e/submitted-revision-smoke.mjs) trong scenario `review`. Lệnh, SHA và kết quả ghi trong PR của #1002 |

## Thuật ngữ

| Sản phẩm | Code/API | Ghi chú |
| --- | --- | --- |
| Bản nháp | `drafts`, `GET /api/v1/drafts/{work_id}` | Sửa được, không phải bản đã gửi |
| Bản chụp | dòng `revisions` | Bất biến từ lúc chụp (trigger `revisions_are_immutable`) |
| Bản đã gửi duyệt | `revisions` có dòng `work_revision_moderation` cùng `(work_id, revision_id)` | Đối tượng của luật này |
| Bản đang công khai | `publications` trỏ tới một revision | Đọc qua Reader `/tac-pham/{id}`; độc lập với luật này |

## Ai đọc được

`GET /api/v1/works/{work_id}/revisions/{revision_id}` trả nội dung khi **đồng thời**:

1. Người gọi có phiên hợp lệ và là chủ tác phẩm.
2. Tài khoản chủ chưa xóa.
3. Lifecycle tác phẩm là Active (không Removed, không AuthorDeleted).
4. Revision thuộc đúng `work_id` đó và đã gửi duyệt (có dòng `work_revision_moderation`).

Đây đúng là ranh giới của `/publication/review`. Mọi kết quả kiểm duyệt đều đọc được nếu bốn điều
kiện trên đúng: chờ, chuyển người duyệt, đã duyệt, từ chối, quyết định đã bị thay, bản đang công khai,
bản khác đang công khai, audience Chỉ mình tôi, đã rút công khai mà lifecycle vẫn Active.
Staff không đi qua đường này; đọc của staff giữ [MOD-15](author-authority.md#3-phạm-vi-đọc-của-kiểm-duyệt-mod-15).

| Tình huống | Kết quả |
| --- | --- |
| Chưa đăng nhập | `401` |
| `work_id` hoặc `revision_id` sai định dạng (theo parser `work_id` hiện có) | `404` |
| Không phải chủ, tài khoản đã xóa, lifecycle khác Active | `404` |
| Revision không tồn tại, thuộc work khác, hoặc là bản chụp chưa gửi | `404` |
| PostgreSQL hoặc phụ thuộc lỗi | `503`, không chuyển thành `404` |

Body lỗi không chứa tiêu đề, nội dung, thẻ hay dấu hiệu phân biệt các lý do `404`.

## Dữ liệu trả về

Sáu trường luôn có gồm `work_id`, `revision_id`, `title`, `document {format, source}`, `tags`,
`created_at` (RFC 3339 của `revision.created_at`). `document` và `title` đi qua cùng bộ chuẩn hóa
`restore` với `GET /api/v1/works/{work_id}/publication`, nên bản lưu ở `schema_version` cũ còn được
hỗ trợ vẫn đọc được. `tags` là thẻ của metadata snapshot gắn với revision, theo cùng phép chiếu
của `/publication`, kể cả revision legacy không có snapshot.

Với [bản có ảnh](../writing/editor-images.md#duyệt-bản-có-ảnh-1221), `images` chứa ID và kích thước
để hiển thị đúng vị trí trong Markdown. Tải từng tệp bằng `GET /api/v1/works/{work_id}/revisions/{revision_id}/images/{asset_id}/content`.
Cùng quyền đọc bản đã gửi kể cả sau khi rút ý định đăng. App kiểm lại trước khi trả byte,
không dùng liên kết nháp, URL kho hay bộ nhớ đệm của trình duyệt.

Không trả `content_hash`, `created_by`, `metadata_snapshot_id`, `draft_matches`, quyết định, lời
nhắn hay lịch sử. Web lấy kết quả kiểm duyệt cho banner từ `/publication/review`, tải song song.
Sửa nháp, đổi thẻ nháp hay đổi pointer sau khi gửi không làm đổi response của cùng revision.

## Nhất quán và hợp đồng

- Owner fence (chủ + tài khoản chưa xóa + lifecycle Active) là một hàm nội bộ dùng chung với
  `read_author_state`, giữ nguyên ngữ nghĩa. Fence và đọc revision chạy trong cùng một transaction
  `REPEATABLE READ, READ ONLY`. Đọc không lấy write lock và không cấp authority cho lệnh nào.
- JSON và Protobuf tương đương về trường và lỗi: `catalog.toml`, `.proto`, mã sinh bằng
  `cargo xtask proto generate`, dòng README hợp đồng và fixture `.json`/`.pb`.
- Không migration, không index mới. Không log `title`, `document` hay `tags`.

## Riêng tư

- Route API là `no-store`, không validator có điều kiện.
- Không tạo lượt xem, Thấm, Nhận xét, sự kiện xếp hạng hay thông báo.
- Product Web không SSR và không serialize nội dung vào HTML hay dữ liệu hydration. Trang có
  `noindex`, không thẻ Open Graph hay mô tả lấy từ nội dung. Không lưu vào IndexedDB, localStorage
  hay cache của service worker. Đăng xuất hoặc đổi tài khoản xóa nội dung và bỏ phản hồi đến muộn.
- Link ngoài trong nội dung đi theo Referrer-Policy hiện hành để URL riêng không lộ sang site khác.
- Không gửi nội dung tới evaluator hay AI provider; đọc lại không mở ca kiểm duyệt.
