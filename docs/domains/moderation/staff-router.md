# Cửa kiểm duyệt Product và Staff (#745)

Mốc kiểm kê trước chuyển là `develop@52f3e9ac`, đã có [PR #767](https://github.com/loveoverflowcom/vink/pull/767).
Axum lắp Product tại `/api/v1` và Staff tại `/api/v1/staff` trong
[`http/mod.rs`](../../../services/vink-app/src/http/mod.rs). Bản API-only và SSR dùng cùng
composition. Origin và cookie Staff theo [hợp đồng #744](../accounts/staff-session.md).
Q02–Q05 và Q14 đã được chốt trong [#747](https://github.com/loveoverflowcom/vink/issues/747). Xem
[đặc tả V1](community-moderation-v1.md) cho preset Product, phạm vi Staff và gate còn cần kiểm.
Product V1 xét bổ nhiệm Moderator toàn Vink theo ADM-01@r3. Xem [current và proposal chờ ký](README.md#quyết-định-theo-revision).

## Cửa vào và lỗi

- **Product** dùng phiên Product hoặc Guest tùy route. Đối với review cộng đồng, chỉ bổ nhiệm Moderator toàn Vink còn hiệu lực cấp quyền, với standing và tự né theo target. Ghi từ
  browser đòi Origin Product. Ghế Admin cấp quyền qua Staff.
- **Staff** dùng cookie Staff và ghế Admin đang hiệu lực. Mỗi method yêu cầu `StaffAdmin`,
  trực tiếp hoặc qua extractor review Staff. GET/HEAD chấp nhận request không gửi Origin,
  nhưng nếu có thì phải đúng một Origin Staff. Ghi yêu cầu đúng Origin Staff. Staff nghiệp
  vụ trả `401` nếu cookie vắng, hết hạn, đã thu hồi hoặc sai purpose, `403 staff_ineligible`
  nếu principal không còn đủ điều kiện, `422 validation_failed` nếu carrier mơ hồ, `503`
  nếu Identity hoặc App không thể xác minh. Các route Staff đều `no-store`, kể cả lỗi.
- **Xác thực lại (#747 Q14).** `POST /moderation/grants`, `POST /moderation/grants/{id}/revoke`,
  `POST /moderation/groups`, thêm/bớt thành viên nhóm, `POST /moderation/automation/mode` khi
  bật lại (`enabled`) hoặc chọn policy Works `ai`/`hybrid`, và `POST /moderation/appeals/{id}/conclude` trả `403
  reauthentication_required` nếu phiên Staff đăng nhập quá 5 phút; không ghi gì. Dừng tự động
  (`paused`, MOD-14), nhận/trả/tiếp quản ca, quyết định ca và đọc không cần. Quyền vẫn kiểm lại
  tại commit. [Staff Session](../accounts/staff-session.md#3-hợp-đồng).
- **Quyền hiện hành** được đọc lại trong snapshot đọc hoặc dưới khóa PostgreSQL khi ghi.
  Các lệnh Staff đồng bộ việc gỡ ghế bằng khóa chia sẻ trên ghế và kiểm standing trước khi
  commit. Lệnh của Moderator khóa bổ nhiệm, kiểm hạn và tự né ở đúng tác phẩm hoặc
  nhận xét. Quyền Product của cùng principal không dùng được ca họ đã giữ bằng ghế Admin.
  Grant vẫn có thể tồn tại song song với ghế. Thu hồi phiên ở Identity có hiệu lực tại lần
  xác minh sau.
- **Đường cũ** của thao tác chỉ dành cho Staff trả `404` khi gửi method và Origin Product
  hợp lệ. Đường cộng đồng giữ URL cũ và kiểm grant. `/kiem-duyet` đã retire theo #555.
  Không có redirect hoặc alias sang Staff. Khi chưa đặt `VINK_STAFF_ORIGIN`, Staff không mount.

## Kiểm kê method/path nghiệp vụ

Các đường dẫn trong bảng tính từ gốc của bề mặt. Mọi GET Axum dưới đây có HEAD cùng admission.
Trước #745 toàn bộ đường dẫn trong bảng ở Product. Cột bề mặt chỉ rõ caller và đường mới.
Tất cả phản hồi trong bảng dùng `no-store`. Lỗi xác thực/capability áp dụng như phần trên.

| Method | Path | Bề mặt và caller | Đích, kết quả và biên kiểm lại |
| --- | --- | --- | --- |
| GET | `/moderation/works/queue` | Product Moderator V1, Staff Admin. E2E publication/review/collections | Hàng chờ toàn Vink sau khi lọc tự né, `200` array, Link trỏ cùng bề mặt. |
| GET | `/moderation/works/queue/page` | Hai cửa như queue. API trực tiếp | `200` page + cursor + authority key, `422` query/cursor. Snapshot cùng quyền và mục. |
| GET | `/moderation/works/cases/{case_id}` | Hai cửa như queue. E2E publication/review | `200` snapshot đã gửi, ghi chú theo bề mặt, `403` thiếu quyền/tự né, `404` target không còn đọc được. |
| POST | `/moderation/works/{work_id}/revisions/{revision_id}/cases` | Hai cửa như queue. E2E review/evaluator-message | Khóa work, kiểm revision đã gửi, `201`, `404`, `409 case_already_open`. |
| GET | `/moderation/works/cases/{case_id}/images/{asset_id}/content` | Hai cửa như chi tiết ca | WebP của đúng bản gửi. Kiểm lại quyền ca sau đọc kho. Ca đóng hoặc sai ảnh trả `404`. |
| POST | `/moderation/works/cases/{case_id}/claim` | Hai cửa như queue. E2E publication/review/collections/evaluator-message | Khóa work/quyền/ca, kiểm target và expected version. `200`, `403`, `404`, `409`. |
| POST | `/moderation/works/cases/{case_id}/release` | Hai cửa như queue. API trực tiếp | Cùng khóa, kiểm target và người giữ, `200`, `403`, `404`, `409`. |
| POST | `/moderation/works/cases/{case_id}/note` | Hai cửa như queue. API trực tiếp | Người giữ hoặc Staff Admin, note ghi cùng version, `200`, `403`, `404`, `409`, `422`. |
| POST | `/moderation/works/cases/{case_id}/escalate` | Hai cửa như queue. API trực tiếp | Cùng khóa, đúng người giữ và target, `200`, `403`, `404`, `409`. |
| POST | `/moderation/works/cases/{case_id}/takeover` | Staff Admin | Cùng khóa và tự né, bắt buộc lý do, `200`, `403`, `404`, `409`, `422`. |
| POST | `/moderation/works/cases/{case_id}/conclude` | Hai cửa như queue. E2E publication/review/collections/evaluator-message | Quyết định đúng ca, revision/hash và version, history, pointer, job và thông báo trong giao dịch. `200`, `403`, `404`, `409`, `422`. |
| GET | `/moderation/comments` | Product Moderator V1, Staff Admin. E2E endorsement/review | Hàng chờ pending, lọc tự né trước count/phân trang. `200`, `403`, `422`. |
| POST | `/moderation/comments/{comment_id}/decisions` | Hai cửa như queue nhận xét. E2E endorsement/review | Khóa quyền/nhận xét/standing. `200`, `403`, `404` (quyền global), `409`, `422`. Audit ghế hoặc ID grant. |
| GET | `/moderation/grants` | Staff Admin. API trực tiếp | `200` directory, ghế và dữ liệu đọc cùng snapshot. |
| POST | `/moderation/grants` | Staff Admin. API tương thích | Payload Works/Comments cũ trả `422` sau khi kiểm ghế và xác thực lại. Staff bổ nhiệm qua `/members/{principal_id}/moderator`. |
| POST | `/moderation/grants/{grant_id}/revoke` | Staff Admin | `204`, `404`, `409`. Khóa grant, ghế và revalidate claim trong giao dịch. |
| GET | `/members` | Staff Admin | Tra handle, tên hiển thị hoặc email đã xác minh. Cursor gắn với actor, query và limit. |
| POST/PATCH/DELETE | `/members/{principal_id}/moderator` | Staff Admin | Bổ nhiệm, gia hạn hoặc thu hồi đúng vai trò Works + Comments và ghi audit. |
| GET | `/moderation/groups`, `/moderation/groups/{group_id}` | Staff Admin | Nhóm và danh sách principal thành viên ở cùng snapshot với ghế người đọc. |
| GET/POST | `/admin-seats` | Staff Admin | Danh sách ghế hoặc cấp ghế kèm lý do và xác thực lại trong 5 phút. |
| POST | `/admin-seats/{principal_id}/reauth` | Staff Admin | Bắt đầu hai yếu tố dành riêng cho thu hồi ghế cuối. |
| DELETE | `/admin-seats/{principal_id}` | Staff Admin | Kiểm và khóa ghế, ghi lý do. Ghế cuối cần xác nhận hậu quả và mã của đúng thao tác. |
| POST | `/moderation/groups` | Staff Admin | `201`, `422`. Ghi nhóm và audit cùng giao dịch. |
| POST | `/moderation/groups/{group_id}/members` | Staff Admin | `204`, `404`, `409`, `422`. Khóa nhóm và ghế, ghi thành viên và audit. |
| DELETE | `/moderation/groups/{group_id}/members/{principal_id}` | Staff Admin | `204`, `404`, `409`. Cùng khóa và revalidate claim của thành viên. |
| GET | `/moderation/automation` | Staff Admin | `200` mode, policy Works, evaluator, đường xử lý và version cùng snapshot ghế. |
| POST | `/moderation/automation/mode` | Staff Admin, xác thực lại khi bật hoặc chọn AI/Hybrid | `200`, `403`, `409`, `422`. Khóa ghế và trạng thái, CAS và ghi audit trong cùng giao dịch. |
| POST | `/reports` | Product Member Active (OP-05 A) | Đích công khai, biên nhận riêng, chống trùng và giới hạn theo tài khoản/mạng. |
| GET/POST | `/moderation/reports*` | Product Moderator V1 hoặc Staff Admin theo bề mặt | Product nhìn báo cáo nội dung đang mở kèm tự né. Staff xử lý báo cáo đã chuyển cấp. Quyết định có version, lý do và audit cùng commit. |
| GET/POST | `/feedback*` | Staff Admin | Phản hồi tài khoản, quyền riêng tư và kỹ thuật. Danh sách chỉ có metadata. Chi tiết có lời gửi và lịch sử. |
| GET | `/system/audit` | Staff Admin | Nhật ký cấu trúc, cursor theo phiên bản hợp đồng và bộ lọc, chỉ đọc. |
| GET | `/system/status` | Staff Admin | Automation, trạng thái cấu hình evaluator, tổng số delivery dead và trạng thái mở đăng nhập Staff. |
| GET | `/moderation/history/works/{work_id}` | Staff Admin | Lịch sử quyết định theo revision/version. `404` nếu thiếu lịch sử kiểm duyệt. |
| GET | `/moderation/comments/{comment_id}` | Staff Admin, tự né | Nguyên văn một nhận xét đang hiển thị hoặc đang ẩn do hậu kiểm, kèm phiên bản để quyết định (`VDR-MODERATION-HIDDEN-COMMENT-READ@r1`). Không có ở Product. |
| GET | `/moderation/history/comments/{comment_id}` | Staff Admin | Lịch sử admission và quyết định theo version, áp dụng che lý do khi tác giả đã gỡ. |
| POST | `/moderation/works/{work_id}/revisions/{revision_id}/corrections` | Staff Admin, xác thực lại trong 5 phút | Lý do và CAS quyết định bắt buộc. Tự né và kiểm hồ sơ phản đối đang mở. Sửa bản cũ giữ con trỏ công khai trên revision khác. |
| GET | `/moderation/appeals` | Staff Admin. E2E review | `200` array hồ sơ mở, tự né và phân trang Link cùng bề mặt. |
| GET | `/moderation/appeals/page` | Staff Admin. API trực tiếp | `200` page + cursor + authority key, `422`. Snapshot ghế và hàng chờ. |
| GET | `/moderation/appeals/{id}` | Staff Admin. E2E evaluator-message | Chỉ snapshot gắn hồ sơ mở còn quyền đọc, `200`, `403`, `404`. |
| GET | `/moderation/appeals/{id}/images/{asset_id}/content` | Staff Admin | WebP theo đúng hồ sơ mở, cùng tự né và quyền như chi tiết. Hết quyền hoặc rút ý định thì không trả byte. |
| POST | `/moderation/appeals/{id}/conclude` | Staff Admin. E2E review/evaluator-message | Khóa tác phẩm, ghế và standing, `200`, `403`, `404`, `409`, `422`. Version và sự kiện kết luận cùng commit. |

Hai route Staff cũ `/moderation/collection-metadata` và `/moderation/collection-metadata/decisions` đã gỡ theo [#1201](https://github.com/loveoverflowcom/vink/issues/1201) (bỏ kiểm duyệt tên/mô tả tuyển tập); cả hai trả `404`. Hàng chờ Work/Comment/Appeal giữ nguyên.

Product còn mount luồng Guest Reader/Khám phá, Bàn viết, thảo luận, phản đối của mình, bộ sưu
tập, Thông báo, hồ sơ và auth theo [hợp đồng HTTP App](../../../services/vink-app/contracts/http/v1/README.md).
Product giữ alias `publication/submit` cho các ca kiểm hiện có. Caller mới dùng
`publication/request-public`. Tác giả chuyển về riêng tư qua `publication/set-private` và đọc
trạng thái qua `publication/state`.
Hai route phản đối của tác giả (`GET /works/{id}/appeals`, `POST /works/{id}/revisions/{id}/appeals`)
vẫn cùng owner/standing/revision, `no-store`, gồm replay lý do đầu và đích Thông báo. Product giữ
các validator, status và cache policy của Reader, không mount Staff qua các module này.

## Vận hành và #734/#739

- `vink-app admin add|remove|list` quản lý ghế qua operator PostgreSQL đã cấp quyền.
  `vink-app moderator appoint|renew|revoke|list` quản lý bổ nhiệm toàn Vink. CLI không dùng cookie HTTP.
- `vink-app tag …` sở hữu catalog và override Taxonomy theo revision. Playground có trang
  `/taxonomy-playground/` (CSS, pkg, fonts) và `GET /api/v1/internal/taxonomy`,
  `GET|POST /api/v1/internal/taxonomy/{revision}`, `POST /api/v1/internal/taxonomy/{revision}/override`
  trong profile local với cờ bật và DB scratch. App kiểm authority phân loại riêng, ghi lại target
  và version, grant Works/Comments và cookie Staff không cấp capability này.
- Worker phân loại mang job/run ID và role PostgreSQL runtime. Kết quả shadow và ghi chú
  kiểm duyệt ở scope nội bộ. Production profile không mount Playground và không chạy provider
  mock/manual của **Taxonomy**. Worker kiểm duyệt tác phẩm có bootstrap riêng theo MOD-06/#536.
  [Owner Taxonomy V2 và Playground](../discovery/taxonomy-playground.md).

## Trình tự chuyển và bàn giao

1. Kiểm #744 đã chạy với Identity phân biệt purpose. Trên scratch, lấy admin seat qua CLI,
   đăng nhập Staff ở origin riêng và đối chiếu `GET /api/v1/staff/auth/session`.
2. Chuyển caller Staff đổi prefix và carrier trong cùng lượt. Thử đọc/ghi thật, theo Link queue
   và xác nhận App từ chối từ origin/Purpose của Product. Moderator Product giữ caller cũ
   trong phạm vi grant. Test browser Product chạy song song với client HTTP Staff dành cho scratch.
3. Khi dừng, khóa phát hành hoặc bỏ cả hai biến Staff, khởi động lại App và thu hồi phiên Staff
   theo [runbook Identity](../accounts/staff-session.md#5-nâng-cấp-dừng-phát-hành-rollback).
   Hạ binary về bản trước #745 sẽ khôi phục quyền ghế Admin qua Product. Chặn các đường
   quản trị cũ ở ingress và xem xét lại quyền trước khi dùng binary đó trên môi trường chia sẻ.
   #745 không có migration.
4. #746 tiếp nhận contract, inventory, và ca browser Staff hai tab/hai origin, namespace và
   late response. Lát Moderator thực hiện Q02–Q05 trên Product và kiểm từng capability, target,
   bổ nhiệm và các negative control cho grant cũ. Mở Staff production sau khi kiểm chứng Q14 và diễn tập edge riêng.
