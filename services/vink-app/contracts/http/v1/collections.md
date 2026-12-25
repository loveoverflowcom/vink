# Tuyển tập cá nhân · HTTP v1

Mọi đường dẫn dưới đây bắt đầu bằng `/api/v1`. Các phản hồi gồm cả lỗi dùng
`Cache-Control: no-store` và không cấp ETag. Kiểu wire nằm trong
[`http::contract::collections`](../../../src/http/contract/collections.rs).
[Fixture](fixtures/collections.public-page.json) minh họa trang cho Reader và Hồ sơ.

## Bàn viết

| Phương thức | Đường dẫn | Payload và kết quả |
| --- | --- | --- |
| GET | `/me/collections?cursor=…` | 20 tuyển tập của phiên hiện tại, `{items,next_cursor}` |
| POST | `/me/collections` | `{name,description?}` → 201 `{collection_id,applied}`, mặc định `private` |
| GET | `/me/collections/{collection_id}` | Metadata, `audience`, `metadata_version`, `order_version`, `members` |
| POST | `/me/collections/{collection_id}/commands` | Lệnh dưới đây → 200 `{collection_id,applied}` |

Mỗi phần tử danh sách riêng có `collection_id`, `name`, `description` tùy chọn và `member_count`. Số này bằng độ dài `members` của chi tiết tại cùng thời điểm, kể cả mục chưa khả dụng. Trường Protobuf số 4 có thể vắng khi đọc từ phiên bản cũ. Web không suy ra 0 nếu thiếu trường. Phản hồi công khai không gửi `member_count`, chỉ dùng `readable_count` đã lọc quyền.

Gửi phiên hợp lệ qua cookie hoặc `Authorization: Bearer`. Mọi lệnh owner gửi `Origin` đúng,
`X-Vink-Expected-Principal` lấy từ phiên đang hiển thị và `Idempotency-Key` là UUID khác nil.
Mỗi thao tác mới dùng một khóa mới. Giữ khóa và payload khi retry sau mất kết nối. Cùng khóa và cùng
lệnh trả lại receipt ban đầu, kể cả sau thao tác ngược hoặc sau xóa tuyển tập. Receipt xác nhận kết quả
của lệnh ban đầu. Đọc detail để lấy quyền và nội dung hiện tại.

| `command` | Trường bổ sung |
| --- | --- |
| `edit` | `expected_metadata_version`, `expected_audience`, `name`, `description?` |
| `delete` | — |
| `add`, `remove` | `work_id` |
| `reorder` | `expected_order_version`, toàn bộ `work_ids` đúng một lần theo thứ tự mới |
| `set_audience` | `expected_metadata_version`, `audience` (`private` hoặc `public`) |

Các lệnh cũ `request_public` và `make_private` đã ngừng hỗ trợ (#1201) và trả
`422 validation_failed` (`field = "command"`) ở cả JSON và Protobuf; chúng không công khai hay
chỉnh sửa bộ. Lệnh `edit` thiếu `expected_audience` cũng trả `422 validation_failed`
(`field = "expected_audience"`) để tab cũ vốn kỳ vọng sửa sẽ ẩn bộ không vô tình công khai nội dung mới.
Trong Protobuf, `CommandRequest` `reserved` các số/tên `6 ("request_public")`, `7 ("make_private")`
và `OwnerCollection` `reserved` `2 ("requested_audience")`, `3 ("review")`.

Owner nhận đủ tối đa 256 `members` theo thứ tự, gồm `{work_id,available,title?,status?}`.
Tựa đề dùng bản đang viết, hoặc revision mới nhất khi thiếu bản đang viết, cùng nguồn với
Bàn viết. App lấy tựa đề và membership trong một câu truy vấn của snapshot owner, không kèm
nội dung tác phẩm. Khi `available=false`, App bỏ trường `title` và Web hiển thị mục không
khả dụng. `status` cho tác giả biết vì sao khách chưa đọc được bài, xét theo thứ tự:
`published` (đang có trong projection công khai, kể cả khi bản sửa chờ duyệt hoặc bị từ chối),
`hidden` (bị ẩn sau kiểm duyệt), `private`, `pending` (chờ evaluator hoặc người duyệt), `rejected`,
`unpublished`. App bỏ trường này khi `available=false`; máy chủ cũ không gửi. Web không hiện gì khi
thiếu trường hoặc gặp giá trị lạ. Phản hồi công khai không có `status`. Các tham chiếu này vẫn có thể đổi thứ tự hoặc bỏ khỏi tuyển tập. Chủ sở hữu có thể thêm
tác phẩm đang còn sống, kể cả bản nháp, bài riêng tư và bài đang chờ xét duyệt. Mỗi cặp tuyển tập/bài chỉ lưu một membership. Bỏ rồi thêm lại đưa bài về cuối.

Sau thay đổi thật, version tương ứng tăng (`edit` và `set_audience` dùng chung `metadata_version`;
`add`, `remove` và `reorder` dùng chung `order_version` độc lập). `applied=false` dùng cho thao tác
vốn đã ở trạng thái yêu cầu. Sửa metadata hợp lệ giữ nguyên `audience` và có hiệu lực ngay sau commit;
công khai bộ không công khai bài viết bên trong. Mã băm receipt giữ nguyên tag cho `create` (1),
`delete` (3), `add` (4), `remove` (5), `reorder` (6); `edit` (2) băm kèm `expected_audience`;
tag `7`/`8` ngưng dùng vĩnh viễn; `set_audience` dùng tag `9`.

Giới hạn kỹ thuật hiện tại là 100 tuyển tập/owner, 256 mục/tuyển tập, 8.192 byte UTF-8 cho từng trường metadata,
và 104 KiB cho request JSON. Tên rỗng hoặc chỉ gồm khoảng trắng, ký tự NUL và trường vượt
8.192 byte bị từ chối `422 validation_failed` đúng `field` (`name` hoặc `description`). Mô tả tùy chọn,
giữ nguyên Unicode và cho trùng tên. Các giới hạn này phục vụ storage, chưa phải quyết định sản phẩm
về số ký tự/quota.

## Hồ sơ và Reader

| Phương thức | Đường dẫn | Kết quả |
| --- | --- | --- |
| GET | `/collections/{collection_id}?cursor=…` | Metadata công khai, `readable_count`, `members: {items,next_cursor}` |
| GET | `/authors/{handle}/collections?cursor=…` | `{items,next_cursor}` với summary và `readable_count` |
| GET | `/works/{work_id}/collections?cursor=…` | Các tuyển tập công khai của bài đang đọc, cùng kiểu như Hồ sơ |
| GET | `/works/{work_id}/collections/{collection_id}/context` | Metadata và vị trí bắt đầu từ 1, số đếm, `previous_work_id`, `next_work_id`. `null` yêu cầu quay về Reader độc lập |

Các trang có tối đa 20 mục. Một mục công khai gồm `work_id`, `revision_id` và `title` từ
pointer Publication tại snapshot đọc. Reader lấy body qua route Reader hiện hành bằng `work_id`,
với quyền được kiểm lại. Tuyển tập công khai có số bài đọc được bằng 0 vẫn trả 200. Work thiếu body
trả 404 ở đường danh sách liên quan. Đóng, xóa, retirement và owner đang bị đình chỉ trả
cùng 404 như ID thiếu. Phản hồi công khai giống nhau cho mọi phiên.

Cursor là token opaque. Truyền nguyên văn cho trang sau của cùng endpoint/scope. Cursor trang bài
gắn với thứ tự WorkId đã lọc, giữ hiệu lực nếu thao tác chỉ đổi membership ẩn. Khi một bài rời
projection hoặc thứ tự đọc được thay đổi, lỗi cursor yêu cầu tải lại từ đầu. Cursor danh sách
gắn với anchor hiện còn đọc được. Cursor owner còn gắn với phiên ban đầu. Reader độc lập không
tự chọn một trong các tuyển tập liên quan.

## Route duyệt cũ đã gỡ (#1201)

Hai route Staff `GET /api/v1/staff/moderation/collection-metadata` và
`POST /api/v1/staff/moderation/collection-metadata/decisions` (cùng mọi đường dẫn Product cũ)
đã gỡ và trả `404`. Kiểm duyệt Work/Comment/Appeal giữ nguyên.

## Lỗi

| HTTP | `error.code` | Xử lý |
| --- | --- | --- |
| 422 | `validation_failed` | Xem `field`; với `cursor` tải trang đầu; với `command`/`expected_audience` tải lại ứng dụng |
| 401 / 403 | `unauthenticated` / `forbidden` / `principal_suspended` | Nạp lại trạng thái phiên và quyền |
| 404 | `not_found` | Tài nguyên thiếu hoặc không khả dụng cho đường hiện tại |
| 409 | `version_conflict` | Dùng `field` và `current_version` để xác định version cần tải lại |
| 409 | `collection_limit_reached` | Đã đầy tuyển tập hoặc quota kỹ thuật theo owner |
| 422 | `idempotency_key_reused` | Tạo khóa riêng cho ý định mới |
| 503 | `dependency_unavailable` | Chờ dependency hồi phục. Retry lệnh với khóa và payload ban đầu |
