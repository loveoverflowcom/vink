# Ấn · HTTP v1

Tên sản phẩm là Ấn; các định danh wire `score`, `rating`, `growth` và route giữ nguyên. Tăng trưởng là metric riêng. Xem [#720](https://github.com/loveoverflowcom/vink/issues/720).

App phục vụ hai route GET cho khách và thành viên. Cả hai cùng đọc biểu diễn công khai và trả `Cache-Control: no-store`, kể cả lỗi. App bỏ qua `If-None-Match`. Cờ `VINK_REPUTATION_READS` mặc định `disabled` ở mọi profile. [Đặc tả miền](../../../../../docs/domains/reputation/specification.md) · [Vận hành và qualification](../../../../../docs/domains/reputation/implementation.md)

## Điểm hiện hành

`GET /api/v1/reputation/authors/{handle}` nhận handle hiện hành. Một câu SQL đọc trạng thái producer, readiness, hồ sơ, standing, fence DEL-05, nợ đang chờ và projection theo khóa chính. Đường đọc tách khỏi hồ sơ hiện có để giữ nguyên body và validator của hồ sơ. Khi sẵn sàng, `score` là số nguyên hiển thị theo công thức r1, làm tròn half-up từ điểm canonical. `as_of` là thời điểm ghi projection, hoặc mốc backfill đối với baseline chưa có dòng. Baseline 1000 chỉ được trả sau các gate. [Fixture điểm](fixtures/reputation-score.json)

`rating_rank` cho biết vị trí của tác giả trên bảng Rating tuần mở, đúng bảng mà liên kết Xếp hạng của hồ sơ mở ra. App đọc bảng đó qua cùng các gate của route bảng rồi đếm vị trí trong các tác giả bảng hiển thị. `{"state":"ranked","position":n}` với n từ 1 đến 100. `{"state":"unranked"}` nghĩa là bảng đủ điều kiện và tác giả ở ngoài top 100. `{"state":"unavailable"}` nghĩa là bảng chưa chứng minh được danh sách, nên không kết luận gì về tác giả. Hạng đọc từ snapshot của bảng, có thể lệch thời điểm với `score`.

## Bảng theo kỳ

`GET /api/v1/reputation/boards/{rating|growth}/{week|month}` nhận ba tham số tùy chọn.

| Tham số | Nghĩa |
| --- | --- |
| `period` | Chỉ số nguyên của kỳ theo lịch UTC+07. Tuần 0 bắt đầu thứ Hai 05/01/1970. Tháng 0 bắt đầu tháng 1 năm 0. Bỏ qua tham số để lấy kỳ hiện hành. |
| `limit` | 1–100, mặc định 20. Tối đa 100 tác giả trong toàn bộ chuỗi trang. |
| `cursor` | Dùng nguyên `next_cursor` của trang trước trên cùng bảng/lịch/kỳ. Sau `stale_cursor`, bắt đầu lại từ trang đầu. |

`entries` giữ thứ tự điểm canonical giảm dần, hòa thì theo PrincipalId tăng dần. Mỗi entry mang `handle`, `pen_name` công khai hiện hành và chỉ số của bảng. Rating trả `score` nguyên. Growth trả `growth_tenths` theo đơn vị 0,1. Ở kỳ mở, worker chụp thêm điểm canonical của chính ứng viên trong cùng transaction với Growth. API trả `score` hiển thị từ bản chụp đó cho mọi trang. Generation mở cũ thiếu điểm trả `unavailable` tới khi worker làm mới. Kỳ đóng chỉ trả Growth khi thiếu điểm cùng thời điểm. `next_cursor: null` đánh dấu hết trang. `snapshot` định danh bảng, lịch, kỳ, generation, version và fence visibility của hợp đồng v1. `as_of` là thời điểm snapshot với kỳ mở và biên cuối loại trừ với kỳ đóng. `period_ends_at` là biên cuối loại trừ của kỳ theo lịch máy chủ. Chỉ trang hoàn chỉnh mang `coverage: "complete"`. Version công thức, chính sách eligibility, metric và revision correction được gửi riêng. [Fixture Growth](fixtures/reputation-growth.json) · [Fixture Rating](fixtures/reputation-rating.json)

Adapter đọc generation mới nhất cùng quyền hiện hành trong một transaction repeatable-read. Nó kiểm coverage của đúng lịch, retention, stale/version, nợ event/maturity trước biên snapshot và fence visibility. Truy vấn theo khóa snapshot lọc quyền hiện hành rồi giới hạn top 100 từ tối đa 150 ứng viên đã lưu. Worker dựng lại khi quyền hoặc dữ liệu lịch sử thay đổi. Query string bảng tối đa 512 byte, cursor tối đa 192 byte.

## Trạng thái khi giữ lại dữ liệu

Body lỗi chỉ có trường `state`.

| HTTP | `state` | Khi nào |
| --- | --- | --- |
| 400 | `invalid_query` | Query sai, trang ngoài giới hạn hoặc kỳ tương lai. |
| 403 | `forbidden` | Hồ sơ bị đình chỉ, handle đã thành alias hoặc thuộc tài khoản bot. |
| 404 | `not_found` | Handle chưa được cấp hoặc sai cú pháp. |
| 409 | `incomplete` | Kỳ một phần, có gap, snapshot stale, visibility đổi hoặc chưa thể chứng minh đủ danh sách. |
| 409 | `stale_cursor` | Cursor sai scope hoặc generation sau khi các gate của bảng đã đạt. |
| 410 | `deleted`, `expired` | Hồ sơ đã retire/xóa, hoặc quá 52 tuần / 12 tháng đóng được giữ. |
| 503 | `disabled` | Cửa đọc hoặc producer đang tắt. |
| 503 | `unavailable` | Chưa backfill, thiếu generation, App DB lỗi, còn nợ authority/maturity/event liên quan hoặc điểm hiện hành đang đợi checkpoint phục hồi. |

Response chỉ dùng dữ liệu công khai cho người nhận. Actor, thành phần I/C, số actor, tuổi tài khoản, nội dung và lý do correction ở ngoài DTO.
