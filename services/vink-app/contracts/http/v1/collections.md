# Tuyển tập cá nhân · HTTP v1

Mọi đường dẫn dưới đây bắt đầu bằng `/api/v1`. Các phản hồi gồm cả lỗi dùng
`Cache-Control: no-store` và không cấp ETag. Kiểu wire nằm trong
[`http::contract::collections`](../../../src/http/contract/collections.rs).
[Fixture](fixtures/collections.public-page.json) minh họa trang cho Reader và Hồ sơ.

## Bàn viết

| Phương thức | Đường dẫn | Payload và kết quả |
| --- | --- | --- |
| GET | `/me/collections?cursor=…` | 20 tuyển tập của phiên hiện tại, `{items,next_cursor}` |
| POST | `/me/collections` | `{name,description?}` → 201 `{collection_id,applied}`, mặc định riêng tư |
| GET | `/me/collections/{collection_id}` | Metadata, `requested_audience`, `review`, `metadata_version`, `order_version`, `members` |
| POST | `/me/collections/{collection_id}/commands` | Lệnh dưới đây → 200 `{collection_id,applied}` |

Mỗi phần tử danh sách riêng có `collection_id`, `name`, `description` tùy chọn và `member_count`. Số này bằng độ dài `members` của chi tiết tại cùng thời điểm, kể cả mục chưa khả dụng. Trường Protobuf số 4 có thể vắng khi đọc từ phiên bản cũ. Web không suy ra 0 nếu thiếu trường. Phản hồi công khai không gửi `member_count`, chỉ dùng `readable_count` đã lọc quyền.

Gửi phiên hợp lệ qua cookie hoặc `Authorization: Bearer`. Mọi lệnh owner gửi `Origin` đúng,
`X-Vink-Expected-Principal` lấy từ phiên đang hiển thị và `Idempotency-Key` là UUID khác nil.
Mỗi thao tác mới dùng một khóa mới. Giữ khóa và payload khi retry sau mất kết nối. Cùng khóa và cùng
lệnh trả lại receipt ban đầu, kể cả sau thao tác ngược hoặc sau xóa tuyển tập. Receipt xác nhận kết quả
của lệnh ban đầu. Đọc detail để lấy trạng thái hiện tại.

| `command` | Trường bổ sung |
| --- | --- |
| `edit` | `expected_metadata_version`, `name`, `description?` |
| `delete` | — |
| `add`, `remove` | `work_id` |
| `reorder` | `expected_order_version`, toàn bộ `work_ids` đúng một lần theo thứ tự mới |
| `request_public` | `expected_metadata_version` |
| `make_private` | — |

Owner nhận đủ tối đa 256 `members` theo thứ tự, gồm `{work_id,available,title?}`.
Tựa đề dùng bản đang viết, hoặc revision mới nhất khi thiếu bản đang viết, cùng nguồn với
Bàn viết. App lấy tựa đề và membership trong một câu truy vấn của snapshot owner, không kèm
nội dung tác phẩm. Khi `available=false`, App bỏ trường `title` và Web hiển thị mục không
khả dụng. Các tham chiếu này vẫn có thể đổi thứ tự hoặc bỏ khỏi tuyển tập. Chủ sở hữu có thể thêm
tác phẩm đang còn sống, kể cả bản nháp, bài riêng tư và bài đang chờ xét duyệt. Mỗi cặp tuyển tập/bài chỉ lưu một membership. Bỏ rồi thêm lại đưa bài về cuối.

Sau thay đổi thật, version metadata hoặc order tương ứng tăng. `applied=false` dùng
cho thao tác vốn đã ở trạng thái yêu cầu. `review` có `idle`, `pending`, `approved`, `rejected`
và `retryable`. `requested_audience=public` diễn tả ý định. Trạng thái công khai còn phụ thuộc
vào review hiện hành và quyền owner. Sửa metadata rút projection công khai về baseline kín.
Gửi `request_public` với version mới để duyệt. Chỉ số `approved` mô tả review đã lưu theo
policy lúc duyệt. Sau đổi policy, cần gửi lại review theo version metadata hiện tại.

Giới hạn kỹ thuật hiện tại là 100 tuyển tập/owner, 256 mục/tuyển tập, 8.192 byte UTF-8 cho từng trường metadata,
và 104 KiB cho request JSON. Tên chỉ gồm khoảng trắng và ký tự NUL bị từ chối. Các giới hạn
này phục vụ storage và kiểm chứng đường ghi, chưa phải quyết định sản phẩm về số ký tự/quota.

## Hồ sơ và Reader

| Phương thức | Đường dẫn | Kết quả |
| --- | --- | --- |
| GET | `/collections/{collection_id}?cursor=…` | Metadata đã duyệt, `readable_count`, `members: {items,next_cursor}` |
| GET | `/authors/{handle}/collections?cursor=…` | `{items,next_cursor}` với summary và `readable_count` |
| GET | `/works/{work_id}/collections?cursor=…` | Các tuyển tập đủ quyền của bài đang đọc, cùng kiểu như Hồ sơ |
| GET | `/works/{work_id}/collections/{collection_id}/context` | Metadata và vị trí bắt đầu từ 1, số đếm, `previous_work_id`, `next_work_id`. `null` yêu cầu quay về Reader độc lập |

Các trang có tối đa 20 mục. Một mục công khai gồm `work_id`, `revision_id` và `title` từ
pointer Publication tại snapshot đọc. Reader lấy body qua route Reader hiện hành bằng `work_id`,
với quyền được kiểm lại. Tuyển tập đã duyệt có số bài được đọc bằng 0 vẫn trả 200. Work thiếu body
trả 404 ở đường danh sách liên quan. Đóng, xóa, retirement và metadata đang duyệt của tuyển tập
trả cùng 404 như ID thiếu. Phản hồi công khai giống nhau cho mọi phiên.

Cursor là token opaque. Truyền nguyên văn cho trang sau của cùng endpoint/scope. Cursor trang bài
gắn với thứ tự WorkId đã lọc, giữ hiệu lực nếu thao tác chỉ đổi membership ẩn. Khi một bài rời
projection hoặc thứ tự đọc được thay đổi, lỗi cursor yêu cầu tải lại từ đầu. Cursor danh sách
gắn với anchor hiện còn đọc được. Cursor owner còn gắn với phiên ban đầu. Reader độc lập không
tự chọn một trong các tuyển tập liên quan.

## Moderation

| Phương thức | Đường dẫn | Kết quả |
| --- | --- | --- |
| GET | `/staff/moderation/collection-metadata` | Tối đa 20 mục `{binding,metadata}` cho Staff Admin đang có ghế, đã bỏ các mục của chính mình |
| POST | `/staff/moderation/collection-metadata/decisions` | `{binding,verdict}`, verdict là `approve` hoặc `reject` → 204 |

Đường ghi gửi Origin và X-Vink-Expected-Principal. Echo toàn bộ binding đã đọc gồm
`collection_id`, `metadata_version`, `review_generation`, `evaluation_id`,
`metadata_digest` dạng 64 ký tự hex và `policy_version`. DB khóa ghế admin, principal,
target và policy khi kết luận. Kết luận lặp cùng binding và verdict trả 204 khi binding
còn hiệu lực. Binding cũ hoặc quyết định đối nghịch trả 409. Quyền dành cho ghế admin
Moderation hiện hành, có recusal khi tự duyệt. Chỉ metadata từ yêu cầu công khai cụ thể
được đưa vào hàng chờ. Lát này dùng kết luận của người có thẩm quyền. Policy và capability
để chuyển metadata sang provider còn chờ. Worker/mock đánh giá tác phẩm không đọc hàng
chờ Collections.

## Lỗi

| HTTP | `error.code` | Xử lý |
| --- | --- | --- |
| 422 | `validation_failed` | Xem `field`; với `cursor` tải trang đầu |
| 401 / 403 | `unauthenticated` / `forbidden` / `principal_suspended` | Nạp lại trạng thái phiên và quyền |
| 404 | `not_found` | Tài nguyên thiếu hoặc không khả dụng cho đường hiện tại |
| 409 | `version_conflict` | Dùng `field` và `current_version` để xác định version cần tải lại |
| 409 | `collection_limit_reached` | Đã đầy tuyển tập hoặc quota kỹ thuật theo owner |
| 409 | `collection_review_stale` | Tải lại hàng chờ |
| 422 | `idempotency_key_reused` | Tạo khóa riêng cho ý định mới |
| 503 | `dependency_unavailable` | Chờ dependency hồi phục. Retry lệnh với khóa và payload ban đầu |
