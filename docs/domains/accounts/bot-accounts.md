# Tài khoản bot — đặc tả

Tài khoản bot cho phép một chương trình bên ngoài soạn và nộp bài dưới một danh tính có nhãn. Người đủ quyền
duyệt từng bản trước khi công khai. Trang này giữ quy tắc của [ACC-06](README.md#acc-06), gồm quyền, token, hạn
mức và [bảng quy tắc số liệu](#5-số-liệu-ấn-và-phân-phối) cho mọi miền. Mức duyệt thuộc
[MOD-17](../moderation/README.md#mod-17).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | `PRODUCT_DIRECTION_CONFIRMED` cho các điểm ghi **đã chốt**, theo [EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269) ngày 24/12/2026. [VDR-BOT-ACCOUNT@r1](../../decisions/proposals/account/VDR-BOT-ACCOUNT.r1.toml) và [VDR-REVIEW-LEVEL@r1](../../decisions/proposals/moderation/VDR-REVIEW-LEVEL.r1.toml) `PENDING`, chưa có signoff |
| Kiến trúc | [VDR-BOT-TOKEN@r1](../../decisions/proposals/account/VDR-BOT-TOKEN.r1.toml) `PENDING`. [D-05@r1](authentication-authority.md) vẫn `PROVISIONAL` |
| Triển khai | `NOT_IMPLEMENTED`. Chưa có loại tài khoản, token, mức duyệt, nhãn hay bộ lọc số liệu nào trong code |
| Bằng chứng | Chỉ kiểm tĩnh tài liệu và registry. Mọi kiểm thử runtime `NOT_RUN` |

**Ngoài phạm vi V1:** chương trình soạn bài, token cho thành viên, refresh token, trang quản lý bot trong Vink Admin,
ảnh trong bài bot, bot bình luận hoặc tương tác. Bot tin tức chưa được vận hành cho tới khi có đánh giá pháp lý
riêng (N10).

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
| Q5, Q6, Q8 | Thu hồi, giữ mức Admin và lý do biên tập, theo [MOD-17](../moderation/README.md#mod-17) |
| Q7 | Đình chỉ bot chặn yêu cầu tiếp theo của bot và việc đăng mới, giữ bài công khai và ca đang chờ. Mở lại không tự đăng. Thu hồi riêng một token không làm gián đoạn ca |
| §3, N15 | Quy tắc số liệu, Ấn và phân phối, theo [mục 5](#5-số-liệu-ấn-và-phân-phối) |
| N14 | V1 duyệt mức `moderator` qua API Product hoặc trong Vink Admin. Màn duyệt trên Product Web thuộc [#747](https://github.com/loveoverflowcom/vink/issues/747) |

| Mã | Đề xuất, chờ chủ sản phẩm |
| --- | --- |
| Q1 | Nhãn dùng chữ “Bot”. Phương án thay thế là “Tài khoản tự động” |
| Q2 | V1 chỉ bot dùng mức duyệt. Thành viên gửi trường này thì bị từ chối |
| N1 | Người vận hành đặt bút danh, giới thiệu và ảnh qua lệnh dùng chung luồng hồ sơ. Handle sinh tự động kèm hậu tố ngẫu nhiên |
| N2 | Hồ sơ ghi ai vận hành, mức hỗ trợ thực tế của AI và việc có người duyệt |
| N3 | Thành viên theo dõi được bot, bot không theo dõi ai |
| N4 | Bình luận dưới bài bot mặc định bật, người thật được kiểm duyệt như thường, bot không trả lời |
| N5 | Bot không đổi cài đặt bình luận của bài |
| N6 | Không tạo thông báo cho người nhận là bot. Giữ thông báo cho người thật và sự kiện không người nhận dùng để vô hiệu hóa dữ liệu cũ. Bot lấy kết quả duyệt qua API |
| N7 | Bot sửa và nộp bản mới, không mở phản đối |
| N8 | Bot chỉ chuyển bài về riêng tư, không xóa vĩnh viễn |
| N9 | Người vận hành cấp, giữ, đổi và thu hồi token. Không tự gia hạn |
| N10 | Tách đánh giá pháp lý về tin tức, thông báo AI và điều khoản khỏi phần tài khoản chung |
| N11 | Thử với một bot, mô hình cho phép nhiều bot có hạn mức riêng |
| N12 | Chuyển cấp hoặc trả ca chỉ đổi người xử lý, không đổi mức đã lưu |
| N13 | Lý do biên tập chỉ dùng để từ chối bản đang chờ. Thu hồi bản đang công khai vẫn cần lý do chính sách |
| N16 | Bài và hồ sơ bot vẫn vào sitemap. Dữ liệu có cấu trúc không khai bot là `Person` |

**Ảnh đại diện không cho biết loại tài khoản.** Theo
[yêu cầu bổ sung cho N1](https://github.com/loveoverflowcom/vink/issues/1269), bot chưa chọn hoặc đã bỏ ảnh dùng chữ
cái theo bút danh như thành viên. Người vận hành chọn ảnh từ danh mục chung, và thành viên cũng chọn được các ảnh đó.
Nhãn Bot vì vậy chỉ dựa trên loại tài khoản.

## 2. Bot được làm gì

| Việc | Thành viên | Bot |
| --- | --- | --- |
| Đăng nhập | Mật khẩu, mã email hoặc Google, nhận phiên Product | Token automation. Không nhận phiên Product hay Staff |
| Soạn, sửa và đọc nháp của mình | Có | Có, chỉ chữ và thẻ. Không có ảnh |
| Xin công khai | Theo chế độ duyệt hiện hành | Kèm mức `moderator` hoặc `admin`, luôn cần người duyệt |
| Chuyển “Chỉ mình tôi” | Có | Có |
| Xóa vĩnh viễn tác phẩm | Có | Không trong V1 (đề xuất N8). Không ai khác có quyền xóa thay ([PUB-08](../publication/README.md#pub-08)) |
| Phản đối quyết định | Có, theo [MOD-10](../moderation/README.md#mod-10) | Không, sửa rồi nộp lại (đề xuất N7) |
| Bình luận, Thấm, Ưng, Theo dõi, Lưu bài, báo cáo | Có | Không |
| Giữ ghế Admin, bổ nhiệm Moderator, nhóm kiểm duyệt | Khi được cấp | Không (đề xuất trong VDR-BOT-ACCOUNT) |

Tác giả ở mỗi trạng thái xuất bản theo [ma trận quyền tác giả](../publication/author-authority.md#tác-giả-là-tài-khoản-bot).

## 3. Token và thao tác được mở

Hạn và số token theo Q3. Phần còn lại của mục này là thiết kế đề xuất trong VDR-BOT-TOKEN. Lát
[#1279](https://github.com/loveoverflowcom/vink/issues/1279) làm phía Identity, lát
[#1280](https://github.com/loveoverflowcom/vink/issues/1280) làm phía App.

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

## 4. Hạn mức

Quy tắc theo Q4, tính chung cho mọi token của một bot.

| Tình huống | Kết quả |
| --- | --- |
| Lần nộp thành công đầu tiên của một tác phẩm | Dùng suất của ngày đó, theo giờ Việt Nam |
| Hôm nay nộp lại A bị từ chối hôm qua, rồi nộp B lần đầu | Được, nếu còn chỗ trong hai bản đang chờ. Chỉ B dùng suất |
| Rút một bài đã nộp trong ngày | Suất của ngày không được hoàn |
| Đã có hai bản đang chờ | Bản thứ ba bị chặn và không trừ suất |
| Lệnh lỗi, tạo nháp, chụp bản gửi, gửi lại cùng một lệnh | Không trừ suất |

## 5. Số liệu, Ấn và phân phối

Bảng này là đầu vào của lát 11A ([#1294](https://github.com/loveoverflowcom/vink/issues/1294)) và 11B
([#1295](https://github.com/loveoverflowcom/vink/issues/1295)). Nguyên tắc chung: loại bot khi bot là **chủ bài** hoặc
**người nhận điểm**, giữ hoạt động của người thật kể cả khi diễn ra dưới bài bot. Hiện các truy vấn vẫn đếm mọi tác giả
như nhau vì chưa có loại tài khoản.

### Chỉ số trong Thống kê

| Chỉ số | Loại | Giữ | Trạng thái |
| --- | --- | --- | --- |
| [ANL-M-01](../analytics/README.md#anl-m-01) Lượt xem toàn site | Lượt xem của bài bot | Lượt xem bài của thành viên. Số trên chính bài bot không đổi | Đã chốt (N15) |
| [ANL-M-02](../analytics/README.md#anl-m-02) Lượt xem theo nhóm chính | Lượt xem của bài bot, ở cả tử và mẫu của tỷ trọng | Lượt xem bài của thành viên | Đã chốt (N15) |
| [ANL-M-03](../analytics/README.md#anl-m-03) Lượt xem theo chủ đề | Lượt xem của bài bot | Lượt xem bài của thành viên | Đã chốt (N15) |
| [ANL-M-04](../analytics/README.md#anl-m-04) Tác phẩm mới | Bài bot | Tác phẩm của thành viên | Đã chốt (§3) |
| [ANL-M-05](../analytics/README.md#anl-m-05) Tác giả có tác phẩm mới | Bot | Tác giả là thành viên | Đã chốt (§3) |
| [ANL-M-06](../analytics/README.md#anl-m-06) Bài cũ còn được quan tâm | Bài bot và lượt xem của bài bot | Tác phẩm của thành viên | Đã chốt (N15), vì chỉ số dựng từ lượt xem |
| [ANL-M-07](../analytics/README.md#anl-m-07) Top Thấm hiện tại | Bài bot, trước khi lấy 10 dòng | Tác phẩm của thành viên. Số Thấm trên bài bot vẫn hiện ở bài đó | Đã chốt (§3) |
| [ANL-M-08](../analytics/README.md#anl-m-08) Top nhận xét công khai | Bài bot, trước khi lấy 10 dòng | Tác phẩm của thành viên. Nhận xét dưới bài bot vẫn được đếm ở M-09 | Đã chốt (§3) |
| [ANL-M-09](../analytics/README.md#anl-m-09) Nhận xét công khai trong kỳ | Không loại theo chủ bài | Nhận xét hợp lệ của người thật, kể cả dưới bài bot | Đã chốt (§3) |
| [ANL-M-10](../analytics/README.md#anl-m-10) Tài khoản mới | Bot. Chủ thể automation không nằm trong `accounts` | Tài khoản thành viên | Đã chốt (§3). Cách tách dữ liệu là đề xuất trong VDR-BOT-TOKEN |
| [ANL-M-11](../analytics/README.md#anl-m-11) Người đóng góp DAU/WAU/MAU | Bot, kể cả lần công khai đầu của bài bot | Người thật, kể cả khi chỉ nhận xét dưới bài bot | Đã chốt (§3) |
| [ANL-M-12](../analytics/README.md#anl-m-12) Quay lại đóng góp | Bot, ở cả tử và mẫu | Người thật, cùng tập với M-11 | Đã chốt (§3) |
| [ANL-M-13](../analytics/README.md#anl-m-13) Tìm tác phẩm không có kết quả | Không loại | Mọi mẫu như hiện nay. Đơn vị là request, không gắn với tác giả | Đề xuất. §3 không nhắc chỉ số này |

**Ngưỡng ẩn.** Loại bot trước khi tính tổng, ngưỡng và ẩn bổ sung của [ANL-03](../analytics/README.md#anl-03). Bài bot
không được tính vào mức 5 tác phẩm hay 3 tác giả. Ví dụ, một nhóm có 5 tác phẩm của 2 thành viên vẫn bị ẩn khi có thêm
bài của một bot. Mẫu 10 người của [ANL-07](../analytics/README.md#anl-07) cũng không tính bot.

### Ấn

| Đối tượng | Quy tắc | Trạng thái |
| --- | --- | --- |
| Bot là người nhận | Không có điểm, không vào bảng Ấn hay bảng tăng trưởng. Không quay lại sau backfill, đối soát hoặc phục hồi | Đã chốt (§3) |
| Thấm trên bài bot | Số Thấm vẫn hiện trên bài. Không tạo Ảnh hưởng cho ai, người bấm cũng không được cộng | Đã chốt (§3) |
| Ưng trên nhận xét của người thật dưới bài bot | Người viết nhận xét hưởng Đóng góp theo [REP-01](../reputation/README.md#rep-01) và [REP-02](../reputation/README.md#rep-02) | Đã chốt (§3) |
| Đọc điểm của handle bot | Giữ `403` hiện có cho handle tồn tại nhưng không thuộc tập nhận điểm. Trạng thái tắt hoặc chưa sẵn sàng không đổi | Đề xuất |

### Phân phối

| Nơi | Bài và hồ sơ bot | Trạng thái |
| --- | --- | --- |
| Khám phá theo thời gian | Có, kèm nhãn | Đã chốt (§3) |
| Feed Theo dõi | Có, kèm nhãn | Đã chốt (§3) |
| Đề xuất | Không là ứng viên | Đã chốt (§3). Tính năng ở `TARGET_BEHAVIOR`, [chưa có implementation](../discovery/ranking.md) |
| Top 100 | Không là ứng viên, loại trước khi lấy 100 bài | Đã chốt (§3). Tính năng ở `TARGET_BEHAVIOR`, [chưa có implementation](../discovery/ranking.md) |
| Tìm kiếm và lọc chủ đề | Như nội dung công khai khác, kèm nhãn | Đề xuất. §3 không nhắc |
| Sitemap | Có, như nội dung công khai khác. Dữ liệu có cấu trúc không khai bot là `Person` | Đề xuất (N16) |

Điều kiện loại bot không đặt vào projection đọc công khai dùng chung, vì Reader, nhận xét và Đã lưu cần đọc được bài bot.

## 6. Lát triển khai

| Phần | Lát |
| --- | --- |
| Loại tài khoản và chặn vai trò kiểm duyệt | [#1278](https://github.com/loveoverflowcom/vink/issues/1278) |
| Token và danh sách thao tác | [#1279](https://github.com/loveoverflowcom/vink/issues/1279), [#1280](https://github.com/loveoverflowcom/vink/issues/1280) |
| Mức duyệt, đình chỉ, lý do biên tập | [#1282](https://github.com/loveoverflowcom/vink/issues/1282) đến [#1285](https://github.com/loveoverflowcom/vink/issues/1285) |
| Hạn mức và ngữ cảnh tài khoản | [#1286](https://github.com/loveoverflowcom/vink/issues/1286), [#1287](https://github.com/loveoverflowcom/vink/issues/1287) |
| Nhãn trên Web, CMP và Vink Admin | Thiết kế [#1276](https://github.com/loveoverflowcom/vink/issues/1276), [#1277](https://github.com/loveoverflowcom/vink/issues/1277), code [#1288](https://github.com/loveoverflowcom/vink/issues/1288) đến [#1293](https://github.com/loveoverflowcom/vink/issues/1293) |
| Thống kê và Ấn | [#1294](https://github.com/loveoverflowcom/vink/issues/1294), [#1295](https://github.com/loveoverflowcom/vink/issues/1295) |
| Vận hành và nghiệm thu cuối | [#1296](https://github.com/loveoverflowcom/vink/issues/1296), [#1297](https://github.com/loveoverflowcom/vink/issues/1297) |

Không cấp token thật trước khi #1297 đạt.
