# Tuyển tập cá nhân

Yêu cầu [COL-01..06](README.md#col-01), AUD-01/02 và PUB-02/04/05/07. USER-09 và D-10/D-16 giữ phạm vi tác phẩm ngắn của chính tác giả. Ngày 30/11/2026, chủ sản phẩm chốt Q1–Q9 chọn A trong [Epic #693](https://github.com/loveoverflowcom/vink/issues/693). Ngày 21/12/2026, chủ sản phẩm đổi Q4 và Q8 trong [#1201](https://github.com/loveoverflowcom/vink/issues/1201) để gỡ kiểm duyệt tên/mô tả tuyển tập, chỉ kiểm tra tên đơn giản và giữ nguyên kiểm duyệt từng tác phẩm. `VDR-PERSONAL-COLLECTIONS@r2` và `VDR-COLLECTIONS-R4@r2` là `PRODUCT_CONFIRMED` theo signoff ngày 22/12/2026 ([registry](../../decisions/README.md#bộ-sưu-tập-cá-nhân)); `O-01@r2` và `O-02@r2` `PRODUCT_CONFIRMED` ngày 25/12/2026.

<!-- vdr: active VDR-PERSONAL-COLLECTIONS@r2 -->

## Luật sản phẩm

| Câu | Luật hiện hành |
| --- | --- |
| Q1 · O-01 | Một WorkId có thể nằm trong nhiều tuyển tập. Mỗi cặp CollectionId–WorkId duy nhất; tuyển tập tham chiếu cùng tác phẩm và cùng lượt xem, nhận xét, Thấm, điểm uy tín. |
| Q2 · O-02 | Mỗi tuyển tập có thứ tự tác giả đặt. Bài mới vào cuối. Giao diện hỗ trợ kéo thả và thao tác lên/xuống, kể cả trên mobile. Lọc quyền trước khi đánh vị trí độc giả. |
| Q3 | Tác giả thêm tác phẩm còn tồn tại của mình, kể cả nháp, riêng tư, chờ duyệt. Độc giả chỉ thấy quyền đọc body của bản công khai hiện hành. |
| Q4 (sửa 21/12/2026, #1201) | Tuyển tập mới mặc định **Chỉ mình tôi**. Tác giả tự đổi trực tiếp **Chỉ mình tôi ↔ Công khai** bằng một thao tác; độc lập với audience, intent và pointer của tác phẩm. |
| Q5 | Tuyển tập công khai đủ điều kiện mở được khi không có bài nào đọc được. Hiển thị trạng thái rỗng và số đếm 0. |
| Q6 | V1 dùng Hồ sơ tác giả, Bàn viết và Reader; feed, Khám phá, search toàn hệ thống và bảng xếp hạng vẫn hoạt động theo miền hiện hành. |
| Q7 | Đọc trong một tuyển tập dùng thứ tự đã lọc của chính tuyển tập đó. Đọc độc lập chỉ hiện các tuyển tập đủ quyền, không tự chọn tuyển tập chính. |
| Q8 (sửa 21/12/2026, #1201) | Bỏ kiểm duyệt tên và mô tả tuyển tập (khi công khai lẫn khi sửa tuyển tập đang công khai). Không gửi duyệt, không tự phê duyệt, không gọi AI evaluator và bỏ quyền duyệt metadata khỏi Staff API. Chỉ kiểm tra đầu vào đơn giản: tên không rỗng/toàn khoảng trắng, không NUL, mỗi trường ≤ 8.192 byte UTF-8, mô tả tùy chọn, cho trùng tên, giữ nguyên Unicode và hiển thị văn bản thuần. Quyền đọc và kiểm duyệt từng bài vẫn do Publication và Moderation quyết định. |
| Q9 | Hiện tên, mô tả tùy chọn và số bài đọc được. V1 không có ảnh bìa. |

Lịch sử Q4/Q8 cũ (#693, 30/11/2026: duyệt tên và mô tả khi xin công khai hoặc sửa tuyển tập công khai) được lưu nguyên vẹn ở [`VDR-PERSONAL-COLLECTIONS@r1`](../../decisions/proposals/collections/VDR-PERSONAL-COLLECTIONS.r1.toml) và migration đã áp dụng `20261214000000_personal_collections.sql`.

## Danh sách của tác giả

Trong Bàn viết, số tác phẩm là số mục trong chi tiết tuyển tập của chính tác giả, kể cả nháp, bài riêng tư và tham chiếu chưa khả dụng chưa bị bỏ. Nếu có mô tả, giữ nguyên mô tả của tác giả, kể cả “Vô đề”. Nếu không có, hiển thị “N tác phẩm”, hoặc “Chưa có tác phẩm” khi N bằng 0. Khi máy chủ cũ không gửi số đếm, chỉ hiện tên.

Ví dụ, một tuyển tập có một bài công khai và hai bản nháp sẽ hiện “3 tác phẩm” trong Bàn viết khi không có mô tả. Nếu cả tuyển tập và bài công khai đều đủ điều kiện, khách chỉ thấy một tác phẩm. Không đưa số đếm của tác giả vào trang công khai hoặc bộ nhớ đệm dùng chung.

## Quyền và projection

`membership(work, collection) ∧ can_read_collection(viewer, collection) ∧ can_read_work_body_now(viewer, work)`

Cột tuyển tập công khai giả định tuyển tập đang ở `audience = public`, chưa bị xóa, owner còn đủ điều kiện (không retired, không xóa tài khoản, không đang bị đình chỉ tạm thời). Không còn phụ thuộc vào trạng thái duyệt metadata hay `collection_metadata_policy`. Publication là nguồn quyền đọc body. Kết quả đọc chỉ tính `Published(PublicWork)`, kể cả r1 còn hợp lệ khi r2 đang chờ duyệt hoặc bị từ chối (PUB-02). Hidden, AuthorDeleted, ReviewWithdrawn và tombstone không tạo item công khai, dù một route trả HTTP 200.

| Tuyển tập | Tác phẩm | Tuyển tập trong Reader độc lập | Item trong tuyển tập | Body độc lập |
| --- | --- | --- | --- | --- |
| Công khai | Đọc được | Có | Có | Có |
| Công khai | Không đọc được | Không hiện membership của bài | Không | Không |
| Riêng tư hoặc owner không đủ điều kiện | Đọc được | Không | Không | Có |
| Riêng tư hoặc owner không đủ điều kiện | Không đọc được | Không | Không | Không |

Khách và người khác nhận cùng NotFound khi tuyển tập thiếu, riêng tư, bị xóa hoặc owner không đủ điều kiện (retired, đã xóa tài khoản, đang đình chỉ). Không dựng ID, tên, số đếm, link, canonical hay hint membership trên route công khai, URL cũ hoặc sitemap cho các tuyển tập đó. Đường owner xử lý metadata, audience hiện hành và thứ tự quản lý của chính mình qua phiên hợp lệ; không dùng cache dùng chung hoặc export IDs tổ chức thành DTO công khai. Owner có thể tổ chức tác phẩm nháp/riêng tư còn hợp lệ theo quyền của mình; đọc tác phẩm vẫn do owner Publication/Draft xử lý. Không đưa nội dung đã xóa hoặc bị kiểm duyệt gỡ vào projection đọc.

Số đếm, vị trí hiển thị và trước/sau dùng danh sách hiện hành đã lọc theo thứ tự tác giả. Khi context không mở được hoặc work không còn thuộc projection, Reader về chế độ độc lập và thực hiện lại quyền riêng của WorkId. Trang danh sách có giới hạn ở adapter; xác minh cursor thuộc tuyển tập, có cùng thứ tự các bài đọc được và anchor vẫn đọc được trong lần đọc đó. Thay đổi chỉ tác động membership ẩn không làm cursor công khai mất hiệu lực. Tuyển tập đóng trả NotFound trước khi xử lý cursor. Cursor lệch trả một lỗi chung để đọc lại trang đầu. Snapshot chỉ sống trong request; requests sau kiểm quyền lại.

## Chuyển trạng thái lõi

| Thao tác | Điều kiện và ảnh hưởng |
| --- | --- |
| Tạo, xóa | Principal Active lấy từ phiên và kiểm lại tại commit. Tạo mặc định **Chỉ mình tôi** (`metadata_version = 1`, `order_version = 1`). Xóa/hàng rào retirement đóng quyền tức thì; xóa tuyển tập không đổi Work. |
| Thêm/bỏ membership | Cùng chủ và WorkId còn sống khi thêm, kiểm lại cả hai owner ở commit. Thêm trùng hoặc bỏ mục đã vắng không đổi state. Bỏ rồi thêm lại vào cuối. Adapter giữ receipt bền cho retry xuyên qua thao tác đối nghịch, để một add cũ không tự khôi phục mục đã bỏ. |
| Reorder | CAS theo `order_version`; add/remove cũng đổi `order_version`. Lệnh phải là hoán vị đúng toàn bộ membership lưu bền. Độc lập với `metadata_version` và `audience`. |
| Sửa metadata (`edit`) | CAS theo `metadata_version` **và** `expected_audience` (ngăn tab cũ vốn kỳ vọng sửa sẽ ẩn tuyển tập vô tình công khai nội dung mới). Sửa hợp lệ giữ nguyên `audience`, cập nhật ngay sau commit và tăng `metadata_version`. Trùng metadata không tăng version. |
| Đổi quyền (`set_audience`) | Principal Active của owner, target và CAS theo `metadata_version`. Đổi trực tiếp `private ↔ public`, tăng `metadata_version` khi thay đổi thật (`applied = true`); nếu đã ở đúng mức thì `applied = false` và không tăng version. Lệnh cũ `request_public` và `make_private` bị từ chối `422` (không diễn giải `request_public` thành công khai ngay). |
| Đóng hoặc retirement | Chuyển riêng tư có hiệu lực ngay sau commit; receipt bền theo khóa lệnh và digest để retry cũ không đảo ngược thay đổi mới hơn. Receipt chỉ xác nhận lệnh ban đầu; client đọc lại detail để biết quyền hiện tại. Account deletion gắn hàng rào ở owner App, trước dọn theo batch; tài khoản mới không dùng lại principal. |

## Dữ liệu nâng cấp và chính sách còn chờ

- **Nâng cấp từ schema trước #1201 (`20270105000000_collections_direct_audience.sql`):** trước khi đổi view `public_personal_collections`, migration khóa `personal_collections`, `collection_metadata_policy` và `collection_metadata_decisions`, đối chiếu đầy đủ điều kiện đọc cũ (kể cả `sha256` digest khớp Rust `Metadata::digest()`). Tuyển tập đang công khai hợp lệ giữ `audience = 'public'` (kể cả trường hợp owner đang bị đình chỉ tạm thời: vẫn bị view ẩn khi đang đình chỉ và tự hiện lại khi gỡ đình chỉ). Mọi tuyển tập `public` còn lại (`idle` sau edit, `pending`, `rejected`, `retryable`, policy cũ, thiếu/sai decision hoặc digest, tên toàn khoảng trắng) được đưa về `audience = 'private'` để tác giả tự công khai lại.
- Bảo toàn ID, tên, mô tả, thành viên, thứ tự, `metadata_version`, `order_version`, receipt, `cursor_key` và toàn bộ lịch sử bảng `collection_metadata_decisions` / `collection_metadata_policy` cho đến khi có quy tắc lưu giữ riêng. Các cột legacy trên `personal_collections` giữ mặc định `review_generation = 0`, `review_status = 'idle'`, con trỏ còn lại `NULL` và được xóa con trỏ (không xóa audit) khi sửa metadata hoặc chuyển về riêng tư để rollback không vi phạm CHECK hay `InvalidStoredState`.
- Giới hạn tên ≤ 80 ký tự hoặc quota sản phẩm mới vẫn là đề xuất chưa có signoff; hiện giữ giới hạn kỹ thuật lưu trữ 8.192 byte UTF-8 mỗi trường, không NUL, tên không toàn khoảng trắng, mô tả tùy chọn, cho trùng tên, 100 tuyển tập/owner và 256 mục/tuyển tập.
- Account: gắn với [vòng đời xóa tài khoản](../accounts/account-deletion.md), `persistence::account_deletion` và `persistence::principal::require_active`, không chờ đến lúc purge. Publication: dùng authority từ [owner xuất bản](../publication/README.md) và `ReaderWork` trong App.
- Lát [#695](https://github.com/loveoverflowcom/vink/issues/695) và [#696](https://github.com/loveoverflowcom/vink/issues/696) đã hoàn tất baseline trước đó; [#1201](https://github.com/loveoverflowcom/vink/issues/1201) là delta gỡ kiểm duyệt tuyển tập.

## Chuyển đổi và khôi phục

1. Chặn ghi tuyển tập, kể cả kết luận Staff, và chờ mọi giao dịch của App cũ kết thúc. Sao lưu và kiểm tra khả năng phục hồi trước khi chạy migration. Khóa bảng chỉ bảo vệ giao dịch nâng cấp. Sau khi nhả khóa, lệnh xin duyệt của App cũ có thể ghi `public` và làm lộ tuyển tập ngay qua view mới.
2. Chạy migration, đối chiếu danh sách tuyển tập đọc được, sitemap và URL rồi đưa App mới vào phục vụ trước Web mới. Tab cũ gặp lỗi 422 khi đổi quyền hoặc sửa thông tin phải tải lại. Không định tuyến Web mới về App cũ vì App cũ không hiểu lệnh đổi quyền và trả detail theo hợp đồng cũ.
3. Nếu kiểm tra thất bại trước khi mở ghi, phục hồi bản sao trước nâng cấp cùng App và Web tương ứng. Sau khi đã mở ghi, dừng ghi và giữ dữ liệu mới. Ưu tiên sửa tiếp trên schema hiện tại. Nếu cần quay lại cơ chế duyệt, dùng migration bù và bản App tương thích với lịch sử migration để khôi phục view cũ có `metadata_digest`, điều kiện duyệt và các chỉ mục cũ. Kiểm tra lại đường đọc và giữ kín các bản sửa chưa duyệt trước khi mở lại. Chỉ đổi binary hoặc phục hồi bản sao cũ sau khi đã có ghi mới có thể làm lộ tuyển tập hoặc làm mất thay đổi của tác giả.

## Phạm vi triển khai và bằng chứng

[Domain](../../../services/vink-app/src/domain/collections.rs), [hợp đồng Application](../../../services/vink-app/src/application/collections.rs) và [Quint/replay](../../../services/vink-app/behavior/collections/README.md) áp dụng mô hình đổi quyền trực tiếp không có trạng thái duyệt metadata. PostgreSQL, [HTTP v1](../../../services/vink-app/contracts/http/v1/collections.md) và Protobuf (`collections.proto`) dùng lệnh `set_audience` (tag 8, digest tag 9) và `edit` kèm `expected_audience` (field 4); hai field cũ `request_public` (6) / `make_private` (7) và `requested_audience` (2) / `review` (3) đã `reserved`. Hai route Staff `/api/v1/staff/moderation/collection-metadata*` đã gỡ khỏi router và catalog.

Bàn viết dùng [LayoutSpec R4](web-layout-r4.md) (đã cập nhật theo #1201) cho danh sách, chi tiết, thêm tác phẩm, Tùy chọn và xóa tuyển tập.
Trang công khai, Hồ sơ và Reader tiếp tục theo [LayoutSpec R3.2](web-layout-r3.md).
