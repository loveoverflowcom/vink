# Tài khoản bot — đặc tả

Tài khoản bot cho phép một chương trình bên ngoài soạn và nộp bài dưới một danh tính có nhãn. Người đủ quyền
duyệt từng bản trước khi công khai. Trang này giữ quy tắc của [ACC-06](README.md#acc-06), gồm quyền, token, hạn
mức và [bảng quy tắc số liệu](#5-số-liệu-ấn-và-phân-phối) cho mọi miền. Mức duyệt thuộc
[MOD-17](../moderation/README.md#mod-17).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | `PRODUCT_DIRECTION_CONFIRMED` cho các điểm ghi **đã chốt**, theo [EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269) ngày 24/12/2026, xác nhận bổ sung khi rà [#1317](https://github.com/loveoverflowcom/vink/pull/1317) ngày 25/12/2026 và khi hoàn thiện [#1280](https://github.com/loveoverflowcom/vink/issues/1280) ngày 30/12/2026 (N4, N5, N8). [VDR-BOT-ACCOUNT@r2](../../decisions/proposals/account/VDR-BOT-ACCOUNT.r2.toml) và [VDR-REVIEW-LEVEL@r1](../../decisions/proposals/moderation/VDR-REVIEW-LEVEL.r1.toml) `PENDING`, chưa có signoff |
| Kiến trúc | [VDR-BOT-TOKEN@r1](../../decisions/proposals/account/VDR-BOT-TOKEN.r1.toml) `PENDING`. [D-05@r1](authentication-authority.md) vẫn `PROVISIONAL` |
| Triển khai | `persistence-api` cho loại tài khoản, chặn vai trò kiểm duyệt và lệnh hồ sơ bot ([#1278](https://github.com/loveoverflowcom/vink/issues/1278), [mục 7](#7-lệnh-vận-hành-tài-khoản-bot)). `persistence-api` ở Identity cho token automation, cộng mục đích `automation` ở client Identity của App ([#1279](https://github.com/loveoverflowcom/vink/issues/1279)). App nhận token bot ở đúng 12 thao tác khi `VINK_AUTOMATION=enabled`, mặc định tắt ([#1280](https://github.com/loveoverflowcom/vink/issues/1280), [mục 3](#app-xử-lý-token-bot)). Ấn loại bot khỏi người nhận ở mọi đường dựng điểm và đường đọc ([#1295](https://github.com/loveoverflowcom/vink/issues/1295), [mục 5](#ấn)). `persistence-api` + worker cho mức duyệt tối thiểu đơn điệu theo tác phẩm (`min_review_level`/`review_level`), đưa bài bot vào hàng chờ người, cô lập evaluator và chặn con trỏ `publications` thiếu cấp ([#1282](https://github.com/loveoverflowcom/vink/issues/1282)). Ca mức `admin` ẩn khỏi Product và được trả về hàng chờ khi nâng mức ([#1283](https://github.com/loveoverflowcom/vink/issues/1283)). Đình chỉ bot tạm dừng mọi lần duyệt đăng ([#1284](https://github.com/loveoverflowcom/vink/issues/1284)). App ghi lý do biên tập, chặn phản đối và lọc thông báo cho bot ([#1285](https://github.com/loveoverflowcom/vink/issues/1285), N13 đã chốt, mặc định N6 và N7 còn chờ). App áp dụng mặc định Q2 và hạn mức Q4 khi nộp bài ([#1286](https://github.com/loveoverflowcom/vink/issues/1286), [mục 4](#4-hạn-mức)). [Ngữ cảnh tài khoản](../../../services/vink-app/contracts/http/v1/README.md#ngữ-cảnh-tài-khoản) trả hạn và hạn mức. [Vink Admin](../moderation/admin-staff-contract.md) nhận diện bot. Bộ lọc Thống kê theo [mục 5](#5-số-liệu-ấn-và-phân-phối) |
| Bằng chứng | [PR #1325](https://github.com/loveoverflowcom/vink/pull/1325) và [nghiệm thu #1278](https://github.com/loveoverflowcom/vink/issues/1278) ghi phạm vi kiểm trên PostgreSQL và Staff API. [PR #1332](https://github.com/loveoverflowcom/vink/pull/1332) và [#1279](https://github.com/loveoverflowcom/vink/issues/1279) ghi kết quả kiểm token ở Identity và client App |

**Loại tài khoản trong API.** [#1288](https://github.com/loveoverflowcom/vink/issues/1288) đã có dữ liệu
ở API và bộ giải mã trên ba client. [PR #1389](https://github.com/loveoverflowcom/vink/pull/1389) ghi kết quả kiểm
ETag và khả năng đọc dữ liệu giữa các phiên bản. Product chỉ gửi `account_kind = "bot"` khi còn được phép hiện tên tác giả bot.
Trường vắng mặt giữ nguyên phản hồi của thành viên và có nghĩa là chưa khai báo. Staff luôn trả `"member"` hoặc
`"bot"` ở danh sách và chi tiết thành viên. Web, Admin và CMP giữ riêng giá trị lạ khi giải mã.
Reader có thể trả loại tài khoản khi bài bị thu hồi, còn bài tự ẩn hoặc đã xóa chỉ trả trạng thái và mã bài.
Đã lưu dùng thông tin tác giả hiện hành trong phiên được phép đọc, bỏ loại tài khoản khi tác giả đã xóa tài khoản.
Khi bài trong Đã lưu không đọc được, dòng riêng tư và hộp thoại [W13 và W14](bot-label-design.md) không thêm nhãn.

**Ngoài phạm vi V1:** chương trình soạn bài, token cho thành viên, refresh token, trang quản lý bot trong Vink Admin,
ảnh trong bài bot, bot bình luận hoặc tương tác. V1 chưa mở vận hành bot tin tức.

**Câu hỏi còn mở:** [trang Điều khoản](legal-pages-design.md) có cần nhắc tài khoản tự động hay không. Câu hỏi nêu ở §4 của
[EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269) và chưa có câu trả lời.

## 1. Điểm đã chốt và điểm còn là đề xuất

Mã H, Q và N theo EPIC #1269. Điểm đã chốt không hỏi lại. Điểm đề xuất là mặc định để các lát làm theo. Câu trả lời
khác của chủ sản phẩm thắng mặc định.

| Mã | Đã chốt ngày 24/12/2026 |
| --- | --- |
| H1 | Bot là một loại tài khoản riêng |
| H2 | Giao diện có nhãn. Luồng gửi bài có tham số xin Moderator hoặc Admin duyệt |
| H3 | Xác thực bằng token có hạn |
| H4 | Nâng cấp API hiện có để bot đọc ngữ cảnh tài khoản, thành viên dùng chung được thì dùng chung |
| Q3 | Token mặc định 30 ngày, tối đa 90 ngày, tối đa hai token còn hiệu lực mỗi bot |
| Q4 | Một tác phẩm mới mỗi ngày và tối đa hai bản đang chờ, theo [mục 4](#4-hạn-mức) |
| Q5 | Moderator được thu hồi đúng bản đang công khai, kể cả bản do Admin duyệt. Moderator không thấy, đọc, nhận hay quyết định ca chờ Admin của bản mới |
| Q6 | Một khi tác phẩm đã yêu cầu Admin, mọi lần nộp tiếp theo của cùng `WorkId` vẫn cần Admin, kể cả sau khi bị từ chối, đổi revision, chuyển riêng tư hoặc xin mức thấp hơn |
| Q7 | Đình chỉ bot chặn yêu cầu tiếp theo của bot và việc đăng mới, giữ bài công khai và ca đang chờ. Sau khi mở lại, người đủ quyền xử lý tiếp, bài không tự đăng. Thu hồi riêng một token không làm gián đoạn ca |
| Q8 | Chỉ bài bot được từ chối vì lý do biên tập riêng. Tác giả có thể sửa rồi nộp lại cùng tác phẩm. Theo [MOD-17](../moderation/README.md#mod-17), lý do này không phải vi phạm chính sách |
| §3, N15 | Quy tắc số liệu, Ấn và phân phối, theo [mục 5](#5-số-liệu-ấn-và-phân-phối) |
| N14 | V1 duyệt mức `moderator` qua API Product hoặc trong Vink Admin. Moderator có màn duyệt tác phẩm tại `/moderation`; mức duyệt riêng cho bài bot đã lưu ở App ([#1282](https://github.com/loveoverflowcom/vink/issues/1282)), đã hiện trong [Vink Admin](https://github.com/loveoverflowcom/vink/pull/1433) |

| Mã | Đã chốt riêng ngày 25/12/2026 khi rà [#1332](https://github.com/loveoverflowcom/vink/pull/1332) |
| --- | --- |
| N9 | Người vận hành cấp, giữ, đổi và thu hồi token. Chương trình bên ngoài dựa vào hạn trả về để nhắc trước 7 ngày. Token không tự gia hạn |
| N11 | Thử một bot trước. Hệ thống hỗ trợ nhiều bot, mỗi bot có hạn mức riêng |

| Mã | Đã chốt riêng ngày 28/12/2026 khi duyệt [LayoutSpec phần bot của Vink Admin](../moderation/admin-layout-spec.md#trạng-thái-duyệt-phần-bot) |
| --- | --- |
| Q1 | Nhãn dùng chữ “Bot”, khác huy hiệu Moderator |
| N12 | Chuyển cấp hoặc trả ca chỉ thay đổi điều phối. Không hạ hay tự nâng mức đã lưu của tác phẩm |
| N13 | Lý do biên tập chỉ dùng để từ chối bản đang chờ. Thu hồi bản đang công khai vẫn cần lý do chính sách |

| Mã | Đã chốt ngày 29/12/2026 theo [VDR-BOT-LABEL@r1](../../decisions/signoffs/account/VDR-BOT-LABEL.r1.toml) |
| --- | --- |
| N2 | Hồ sơ có nhãn Bot và giới thiệu tự do. Không bắt buộc khai báo đơn vị vận hành, mức dùng AI hay việc duyệt như B4 của đề xuất r2. Khi trống dùng [câu dự phòng D9](bot-label-design.md#d9--câu-chữ) |
| N3 | Thành viên được theo dõi và bỏ theo dõi bot. Bot không theo dõi ai |

| Mã | Đã chốt ngày 30/12/2026 khi hoàn thiện [#1280](https://github.com/loveoverflowcom/vink/issues/1280) |
| --- | --- |
| N4 | Bình luận dưới bài bot mặc định bật, người thật được kiểm duyệt như thường, bot không trả lời |
| N5 | Token V1 không được gọi `PUT /works/{id}/discussion/settings`. Muốn tắt riêng bình luận khi bài vẫn công khai cần quyết định về quyền tác giả theo [COM-07](../discussion/README.md#com-07). Thu hồi xuất bản ảnh hưởng cả bài |
| N8 | Bot chỉ chuyển bài về riêng tư, không xóa vĩnh viễn |

| Mã | Đề xuất, chờ chủ sản phẩm |
| --- | --- |
| Q2 | V1 chỉ bot dùng `review_level`. Thành viên không gửi trường này thì giữ luồng cũ, gửi trường này thì nhận `403` |
| N1 | Người vận hành đặt bút danh, giới thiệu và ảnh qua lệnh dùng chung luồng hồ sơ. Handle sinh tự động kèm hậu tố ngẫu nhiên |
| N6 | Không tạo thông báo cho người nhận là bot. Giữ thông báo cho người thật và sự kiện không người nhận dùng để vô hiệu hóa dữ liệu cũ. Bot lấy kết quả duyệt qua API |
| N7 | Bot sửa và nộp bản mới, không mở phản đối. Cả trạng thái xuất bản và lịch sử quyết định trả `can_appeal=false` cho bot. Quyền của thành viên theo [MOD-10](../moderation/README.md#mod-10) giữ nguyên |
| N10 | Tách đánh giá pháp lý về tin tức, thông báo AI và điều khoản khỏi phần tài khoản chung. Chờ đánh giá chuyên môn trước khi vận hành bot tin tức |
| N16 | Bài và hồ sơ bot vẫn vào sitemap. Dữ liệu có cấu trúc không khai bot là `Person` |

**Ảnh mặc định đã chốt riêng ngày 25/12/2026.** Theo [bổ sung cho N1](https://github.com/loveoverflowcom/vink/issues/1269#issuecomment-8030591600),
khi chưa chọn hoặc đã bỏ ảnh, bot dùng chữ cái theo bút danh như thành viên (`avatar_id` để trống).
Cách đặt hồ sơ và chọn ảnh ở N1 vẫn là đề xuất. Theo đó, người vận hành chọn ảnh từ danh mục chung, gồm nhóm
[Robot văn chương](https://github.com/loveoverflowcom/vink/pull/1302) mà thành viên cũng dùng được. Nhãn bot dựa vào loại tài khoản, độc lập với ảnh.

## 2. Bot được làm gì

| Việc | Thành viên | Bot |
| --- | --- | --- |
| Đăng nhập | Mật khẩu, mã email hoặc Google, nhận phiên Product | Token automation. Không nhận phiên Product hay Staff |
| Soạn, sửa và đọc nháp của mình | Có | Có, chỉ chữ và thẻ. Không có ảnh |
| Xin công khai | Theo chế độ duyệt hiện hành | Kèm mức `moderator` hoặc `admin`, luôn cần người duyệt |
| Chuyển “Chỉ mình tôi” | Có | Có |
| Xóa vĩnh viễn tác phẩm | Có | Không trong V1 (N8). Không ai khác có quyền xóa thay ([PUB-08](../publication/README.md#pub-08)) |
| Phản đối quyết định | Có, theo [MOD-10](../moderation/README.md#mod-10) | Không, sửa rồi nộp lại (đề xuất N7) |
| Bình luận, Thấm, Ưng, Theo dõi, Lưu bài, báo cáo | Có | Ngoài phạm vi V1. Chi tiết về theo dõi và bình luận theo N3–N5 |
| Giữ ghế Admin, bổ nhiệm Moderator, nhóm kiểm duyệt | Khi được cấp | Không (đề xuất trong VDR-BOT-ACCOUNT) |

Tác giả ở mỗi trạng thái xuất bản theo [ma trận quyền tác giả](../publication/author-authority.md#tác-giả-là-tài-khoản-bot).

## 3. Token và thao tác được mở

Hạn và số token theo Q3. Chủ sản phẩm đã chốt phạm vi 12 thao tác V1, cách từ chối token
và cách đọc lại nháp khi xung đột trong [#1280](https://github.com/loveoverflowcom/vink/issues/1280#issuecomment-8208246312).
Đề xuất kiến trúc `VDR-BOT-TOKEN@r1` vẫn `PENDING`. [#1279](https://github.com/loveoverflowcom/vink/issues/1279)
triển khai phía Identity, [#1280](https://github.com/loveoverflowcom/vink/issues/1280) phía App.

Token chỉ dùng được cho 12 cặp phương thức và đường dẫn dưới `/api/v1`, trên tài nguyên của chính bot:

| Cặp | Dùng để |
| --- | --- |
| `GET /auth/session/account` | Loại tài khoản, hạn token đang dùng, hạn mức còn lại |
| `GET /author/works` | Bài đã đăng, đang chờ, bị từ chối |
| `GET /works/{id}/publication/state` · `GET /works/{id}/publication/review` | Trạng thái và lý do của quyết định |
| `POST /drafts` · `GET /drafts/{id}` · `PUT /drafts/{id}` | Soạn và sửa |
| `GET /drafts/{id}/tags` · `PUT /drafts/{id}/tags` | Thẻ của nháp |
| `POST /works/{id}/snapshots` | Chụp bản gửi |
| `POST /works/{id}/publication/request-public` · `POST /works/{id}/publication/set-private` | Xin công khai, chuyển riêng tư |

Đường dẫn công khai như `GET /works` và `GET /tags` gọi không kèm token. Cặp mới thêm vào API mặc định không mở cho bot.

### App xử lý token bot

[Lớp chặn ở router](../../../services/vink-app/src/http/automation.rs) chạy trước mọi handler, route công khai và đường dẫn cũ.
Lớp này so phương thức với mẫu route đã khớp. Request có tiền tố `vink_a1_` trong `Authorization` hoặc `Cookie`
không bao giờ được xử lý như khách hay chủ của cookie. App kiểm cổng, cách gửi token rồi mới kiểm
cặp phương thức và đường dẫn. Chỉ khi qua cả ba bước, App mới hỏi Identity.

| Tình huống | Trả lời |
| --- | --- |
| Cổng `VINK_AUTOMATION` tắt hoặc thiếu | `401 unauthenticated` ở mọi đường dẫn |
| Cổng mở nhưng cách gửi sai, như hai header `Authorization`, kèm `Cookie`, sai dạng `Bearer` hoặc có ký tự bị cấm | `401 unauthenticated` ở mọi đường dẫn, đếm theo mạng |
| Gửi đúng dạng Bearer ngoài 12 cặp, kể cả host Staff | `403 forbidden` dù token đúng hay sai, không hỏi Identity và không đếm |
| Trong 12 cặp, Identity từ chối token sai, hết hạn hoặc đã thu hồi | Cùng trả `401 unauthenticated`, đếm theo mạng |
| Token đúng nhưng chủ thể chưa gắn với bot | `401 unauthenticated`, không tự tạo principal |
| Bot bị đình chỉ | `403 principal_suspended`. Người duyệt bài của bot nhận [`409 author_suspended`](../moderation/implementation.md#đình-chỉ-bot-tạm-dừng-duyệt-đăng-1284) |
| Identity hoặc database App không trả lời được | `503 dependency_unavailable`, không đếm là token sai |
| Lệnh ghi không có `Origin` | Được, chỉ sau khi Identity xác nhận `automation` |
| Lệnh ghi có `Origin` khác origin công khai | `403 forbidden` |
| Quá 60 lệnh ghi mỗi phút, tính chung mọi token của bot | `429 rate_limited` kèm `Retry-After` |

`HEAD` theo quyền của `GET`. Mọi phản hồi cho bot là `no-store`. Từ lần bị đếm thứ 31 trong 15 phút,
App trả `429` kèm `Retry-After`. Token đúng vẫn dùng được trên mạng đó.
Lệnh ghi kiểm lại đình chỉ trong giao dịch. Thu hồi token có hiệu lực từ request kế tiếp, không dừng request đã qua bước xác minh.
Ngữ cảnh tài khoản của bot không có `notification_scope` và `web_push_available`.

Khi phiên bản cũ, cả hai lệnh `PUT` đều trả `409 version_conflict` và không ghi đè.
Với `PUT /drafts/{id}`, lỗi chỉ kèm `current_version`. Chương trình đọc lại nội dung đã lưu
qua `GET /drafts/{id}`. Với `PUT /drafts/{id}/tags`, lỗi kèm cả `current_version` và `tags`.

## 4. Hạn mức

Theo Q4, mỗi bot có một suất mỗi ngày theo `Asia/Ho_Chi_Minh` và tối đa hai bản đang chờ. Tính chung cho mọi token của bot, theo `WorkId`.

| Tình huống | Kết quả |
| --- | --- |
| Lần nộp thành công đầu tiên của một `WorkId` | Dùng suất của ngày đó |
| Hôm nay nộp lại A bị từ chối hôm qua, rồi nộp B lần đầu | Được, nếu còn chỗ trong hai bản đang chờ. Chỉ B dùng suất |
| Rút một bài đã nộp trong ngày | Suất của ngày không được hoàn |
| Đã có hai bản đang chờ | Bản thứ ba bị chặn và không trừ suất |
| Lệnh lỗi, tạo nháp, chụp bản gửi, gửi lại cùng một lệnh | Không trừ suất |

Theo mặc định Q2, bot gửi `review_level` là `moderator` hoặc `admin`. Biên nhận trả mức cao hơn giữa
yêu cầu và mức đã lưu của tác phẩm. Khi trùng khóa, App đối chiếu mức đã yêu cầu. Xem
[hợp đồng nộp bài](../../../services/vink-app/contracts/http/v1/README.md#bot-nộp-bài) và
[cách đếm trong giao dịch](../publication/implementation.md#hạn-mức-nộp-bài-của-bot).

## 5. Số liệu, Ấn và phân phối

Bảng này là đầu vào của lát 11A ([#1294](https://github.com/loveoverflowcom/vink/issues/1294)) và 11B
([#1295](https://github.com/loveoverflowcom/vink/issues/1295)). [VDR-BOT-ACCOUNT@r2](../../decisions/proposals/account/VDR-BOT-ACCOUNT.r2.toml)
ghim các bảng và ngưỡng dưới đây. Các dòng đề xuất vẫn chờ quyết định. Bảng Ấn đã có trong
mã App ([đặc tả Ấn, mục 4](../reputation/specification.md#4-eligibility-trưởng-thành-và-backfill)). [Thống kê](../analytics/implementation.md#thống-kê-cộng-đồng-1294) lọc theo loại tài khoản trước khi tính ngưỡng ẩn.

Áp dụng các điều kiện công khai, thời gian và chống trùng của [từ điển chỉ số](../analytics/metric-dictionary.md).
Lọc theo chủ bài ở M-01 đến M-08. Ở M-09, M-11 và M-12, xét người viết nhận xét hoặc phản hồi độc lập với chủ bài.
Một lượt xem của người thật trên bài bot vẫn bị loại theo N15.

### Chỉ số trong Thống kê

| Chỉ số | Loại | Giữ | Trạng thái |
| --- | --- | --- | --- |
| [ANL-M-01](../analytics/README.md#anl-m-01) Lượt xem toàn site | Lượt xem của bài bot | Lượt xem bài của thành viên. Số trên chính bài bot không đổi | Đã chốt (N15) |
| [ANL-M-02](../analytics/README.md#anl-m-02) Lượt xem theo nhóm chính | Lượt xem của bài bot, ở cả tử và mẫu của tỷ trọng | Lượt xem bài của thành viên | Đã chốt (N15) |
| [ANL-M-03](../analytics/README.md#anl-m-03) Lượt xem theo chủ đề | Lượt xem của bài bot | Lượt xem bài thành viên ở từng chủ đề gốc liên quan | Đã chốt (N15) |
| [ANL-M-04](../analytics/README.md#anl-m-04) Tác phẩm mới | Bài bot | Bài thành viên còn công khai, có lần công khai đầu `exact` trong kỳ | Đã chốt (§3) |
| [ANL-M-05](../analytics/README.md#anl-m-05) Tác giả có tác phẩm mới | Bot | Mỗi tác giả khác nhau của tập M-04 một lần | Đã chốt (§3) |
| [ANL-M-06](../analytics/README.md#anl-m-06) Bài cũ còn được quan tâm | Bài bot và tổng lượt xem của các bài đó | Bài thành viên có lần công khai đầu (`exact` hoặc `legacy`) cách đầu kỳ ít nhất 90 ngày và có lượt xem trong kỳ, kèm tổng lượt | Đã chốt theo N15, xác nhận cho M-06 ngày 25/12/2026 |
| [ANL-M-07](../analytics/README.md#anl-m-07) Top Thấm hiện tại | Bài bot, trước khi lấy 10 dòng | Bài thành viên, tính Thấm trên bản đang công khai. Số Thấm trên bài bot vẫn hiển thị trên chính bài đó | Đã chốt (§3) |
| [ANL-M-08](../analytics/README.md#anl-m-08) Top nhận xét công khai | Bài bot, trước khi lấy 10 dòng | Bài thành viên, xếp theo nhận xét gốc và phản hồi còn công khai. M-09 vẫn đếm thảo luận hợp lệ dưới bài bot | Đã chốt (§3) |
| [ANL-M-09](../analytics/README.md#anl-m-09) Nhận xét công khai trong kỳ | Không lọc theo chủ bài | Nhận xét gốc và phản hồi của người thật tạo trong kỳ, còn công khai trên bài đủ điều kiện, kể cả bài bot | Đã chốt (§3) |
| [ANL-M-10](../analytics/README.md#anl-m-10) Tài khoản mới | Bot | Đăng ký thành viên theo ngày, kể cả tài khoản bị vô hiệu hóa về sau | Đã chốt (§3). Tách chủ thể automation khỏi `accounts` là đề xuất trong VDR-BOT-TOKEN |
| [ANL-M-11](../analytics/README.md#anl-m-11) Người đóng góp DAU/WAU/MAU | Bot, kể cả lần công khai đầu của bài bot | Mỗi người một lần trong cửa sổ 1/7/30 ngày nếu có lần công khai đầu `exact` hoặc viết nhận xét hay phản hồi công khai hợp lệ, kể cả dưới bài bot | Đã chốt (§3) |
| [ANL-M-12](../analytics/README.md#anl-m-12) Quay lại đóng góp | Bot ở cả tử và mẫu, trước khi tính ngưỡng | Mẫu số theo người đóng góp ngày D của M-11. Tử số chỉ tính người trong mẫu đóng góp lại đúng ngày D+1, D+7 hoặc D+30 | Đã chốt (§3) |
| [ANL-M-13](../analytics/README.md#anl-m-13) Tìm tác phẩm không có kết quả | Không lọc theo chủ bài | Mẫu tìm kiếm hợp lệ theo ANL-08, tính theo yêu cầu đến máy chủ, kể cả khi kết quả rỗng | Đề xuất. §3 không nhắc chỉ số này |

**Ngưỡng ẩn.** Với các ô áp dụng [ANL-03](../analytics/README.md#anl-03), loại bài bot trước khi tính tổng, xét ngưỡng
và ẩn bổ sung. Thêm bài bot vào 4 bài của 3 người hoặc 5 bài của 2 người vẫn phải ẩn ô. Đối chứng 5 bài của 3 người
đủ ngưỡng trước khi xét ẩn bổ sung. Với M-12, loại bot trước khi xét ngưỡng 10 người khác nhau của
[ANL-07](../analytics/README.md#anl-07). Ngưỡng này không áp cho M-11.

### Ấn

| Đối tượng | Quy tắc | Trạng thái |
| --- | --- | --- |
| Bot là người nhận | Không có điểm, không vào bảng Ấn hay bảng tăng trưởng. Không quay lại sau backfill, đối soát hoặc phục hồi | Đã chốt (§3) |
| Thấm trên bài bot | Số Thấm vẫn hiện trên bài. Không tạo Ảnh hưởng cho ai, người bấm cũng không được cộng | Đã chốt (§3) |
| Ưng hợp lệ trên nhận xét đủ điều kiện của người thật dưới bài bot | Người viết nhận xét hưởng Đóng góp theo [REP-01](../reputation/README.md#rep-01) và [REP-02](../reputation/README.md#rep-02) | Đã chốt (§3) |
| Đọc điểm của handle bot | Giữ `403` hiện có cho handle tồn tại nhưng không thuộc tập nhận điểm. Trạng thái tắt hoặc chưa sẵn sàng không đổi | Đề xuất |

### Phân phối

| Nơi | Phạm vi với bot | Trạng thái |
| --- | --- | --- |
| Khám phá theo thời gian | Giữ bài công khai có nhãn | Đã chốt (§3) |
| Feed Theo dõi | Giữ bài công khai có nhãn của bot được theo dõi | Đã chốt (§3) |
| Đề xuất | Loại bài bot trước khi xếp hạng | Đã chốt (§3). Tính năng ở `TARGET_BEHAVIOR`, [chưa có implementation](../discovery/ranking.md) |
| Top 100 | Loại bài bot trước khi xếp hạng và lấy 100 bài | Đã chốt (§3). Tính năng ở `TARGET_BEHAVIOR`, [chưa có implementation](../discovery/ranking.md) |
| Tìm kiếm và lọc chủ đề | Giữ bài công khai có nhãn theo bộ lọc hiện hành | Đề xuất. §3 không nhắc |
| Sitemap | Giữ bài và hồ sơ bot đủ điều kiện công khai. Dữ liệu có cấu trúc không khai bot là `Person` | Đề xuất (N16) |

Giữ nguyên quyền đọc bài bot công khai ở Reader, nhận xét và Đã lưu. Chỉ áp bộ lọc loại bot ở nơi cần tính số liệu, điểm hoặc thứ hạng.

## 6. Lát triển khai

| Phần | Lát |
| --- | --- |
| Loại tài khoản và chặn vai trò kiểm duyệt | [#1278](https://github.com/loveoverflowcom/vink/issues/1278) |
| Token và danh sách thao tác | [#1279](https://github.com/loveoverflowcom/vink/issues/1279), [#1280](https://github.com/loveoverflowcom/vink/issues/1280) |
| Mức duyệt, đình chỉ, lý do biên tập | [#1282](https://github.com/loveoverflowcom/vink/issues/1282) đến [#1285](https://github.com/loveoverflowcom/vink/issues/1285) |
| Hạn mức và ngữ cảnh tài khoản | [#1286](https://github.com/loveoverflowcom/vink/issues/1286), [#1287](https://github.com/loveoverflowcom/vink/issues/1287) |
| Nhãn trên Web, CMP và Vink Admin | [LayoutSpec nhãn Bot](bot-label-design.md). Thiết kế [#1276](https://github.com/loveoverflowcom/vink/issues/1276), [#1277](https://github.com/loveoverflowcom/vink/issues/1277), code [#1288](https://github.com/loveoverflowcom/vink/issues/1288) đến [#1293](https://github.com/loveoverflowcom/vink/issues/1293) |
| Thống kê và Ấn | [#1294](https://github.com/loveoverflowcom/vink/issues/1294), [#1295](https://github.com/loveoverflowcom/vink/issues/1295) |
| Vận hành và nghiệm thu cuối | [#1296](https://github.com/loveoverflowcom/vink/issues/1296), [#1297](https://github.com/loveoverflowcom/vink/issues/1297) |

Không cấp token thật trước khi #1297 đạt. Xem [runbook vận hành và xử lý sự cố](bot-operations.md).

## 7. Lệnh vận hành tài khoản bot

Chỉ `vink-app bot` tạo được bot. Lệnh chạy bằng role runtime App và nhận subject UUID do Identity cấp. App không đọc
database của Identity. Cách đặt hồ sơ qua lệnh theo mặc định của đề xuất N1.

| Lệnh | Kết quả |
| --- | --- |
| `vink-app bot create <subject-uuid> <bút danh>` | Tạo principal, binding, hồ sơ và handle trong một giao dịch. Chạy lại cùng subject trả về bot cũ, không đổi bút danh |
| `vink-app bot rename <principal-uuid> <bút danh>` | Đổi bút danh, giữ handle |
| `vink-app bot bio <principal-uuid> [<giới thiệu>]` | Đặt giới thiệu. Bỏ trống để xóa |
| `vink-app bot avatar <principal-uuid> <avatar-id\|none>` | Chọn ảnh từ danh mục chung, ví dụ `robot-but-do`. `none` trở lại chữ cái theo bút danh |
| `vink-app bot list` | Principal, subject, bút danh, handle, ảnh và trạng thái đình chỉ |
| `vink-app principal suspend\|reinstate <principal-uuid> …` | Đình chỉ hoặc mở lại, như với thành viên. Hồ sơ của bot đang bị đình chỉ không sửa được |

Lệnh sửa hồ sơ dùng cùng bộ kiểm dữ liệu với thành viên và từ chối principal là thành viên. Mã thoát `2` nghĩa là đầu vào sai
hoặc bị từ chối, không ghi gì.

PostgreSQL giữ các quy tắc sau với mọi người ghi, kể cả SQL trực tiếp
([migration](../../../services/vink-app/migrations/20270110000000_principal_kind.sql)):

- `principals.kind` cố định từ lúc tạo. Bot chỉ gắn với subject `vink-automation`, thành viên chỉ gắn với nguồn khác.
- Bot không có ghế Admin, bổ nhiệm, quyền kiểm duyệt trực tiếp hay chỗ trong nhóm kiểm duyệt. Lệnh App báo lỗi và thoát mã `2`,
  Staff API trả `409 bot_role_forbidden` khi cấp ghế, bổ nhiệm hoặc thêm bot vào nhóm.
  Đường cũ `POST /moderation/grants` vẫn từ chối cấp trực tiếp quyền `works` hoặc `comments` với mã `422` cho mọi tài khoản.

[Tệp rollback](../../../services/vink-app/migrations-rollback/20270110000000_principal_kind.down.sql)
chỉ chạy khi chưa có bot. Nếu đã có bot, PostgreSQL giữ nguyên loại tài khoản và lịch sử migration.
