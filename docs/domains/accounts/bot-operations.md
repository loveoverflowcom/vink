# Vận hành tài khoản bot

**Đang có sự cố?** [Lộ một token](#lộ-một-token) · [Dừng cả bot](#dừng-cả-bot) ·
[Thu hồi một bài](#thu-hồi-một-bài) · [Đóng cổng toàn hệ thống](../../../infra/production/README.md#nâng-cấp-và-quay-lui-bot).

Áp dụng cho [ACC-06](bot-accounts.md). Diễn tập bằng dữ liệu giả trên cụm thử riêng.
Không cấp token thật trước [#1297](https://github.com/loveoverflowcom/vink/issues/1297) và phê duyệt vận hành.
Thử một bot trước. Chưa vận hành bot tin tức.

## Trước khi gõ lệnh

- Xác nhận môi trường, SHA, đúng hai DB và người phụ trách. Dùng binary cùng bản đang chạy.
  Chạy `vink-identity` trong môi trường runtime Identity (`VINK_IDENTITY_DATABASE_URL`),
  `vink-app` trong môi trường runtime App (`DATABASE_URL`, `VINK_PUBLIC_ORIGIN` và cấu hình của bản đó).
  Không chuyển URL giữa hai bên, không dùng role migration. Dừng nếu sai chủ thể, lệnh lỗi hoặc không rõ đã commit chưa.
- Dùng terminal kín, tắt ghi phiên, `set +x`. Không dùng `tee`, `curl -v`, trace, log body/header hay đưa bí mật
  vào đối số, lịch sử shell, URL, Git hoặc phiếu sự cố. Ghi sổ hạn chế truy cập gồm môi trường, người giữ,
  nhãn máy, UUID, hạn UTC, thời điểm cấp và thu hồi. Chỉ kho bí mật và tiến trình được phép mới giữ giá trị token.
- Thay `$SUBJECT` bằng UUID do **Identity** cấp, `$BOT` bằng UUID **principal** do App cấp,
  `$OLD_ID` bằng UUID của **một token**. So khớp cả ba qua `vink-app bot list` và
  `vink-identity automation token list "$SUBJECT"` trước khi đổi trạng thái. Không suy UUID từ tên hoặc ảnh.

## Lộ một token

1. Dừng chương trình đang dùng token lộ. Xác nhận ID từ sổ và danh sách. Nếu chưa khoanh được phạm vi,
   [đình chỉ cả bot](#dừng-cả-bot) ngay. Không chờ cấp khóa thay thế.
2. `vink-identity automation token revoke "$OLD_ID"` phải trả `revoked` hoặc `already revoked`.
   Liệt kê lại, kiểm đúng ID là `revoked`. Lần gọi kế bằng token cũ phải trả `401` nếu vẫn còn bản giữ an toàn.
   Token khác còn hiệu lực vẫn đọc được. Lệnh đã qua xác minh có thể hoàn tất.
3. **Ca chờ tiếp tục được xử lý, bài công khai vẫn hiện.** Rà thay đổi, lần xác minh theo `token_id` và
   bản đã nộp từ lúc nghi lộ. Báo người duyệt nếu có bài khả nghi. [Thu hồi riêng](#thu-hồi-một-bài) khi cần.
   Cô lập và xử lý máy bị lộ, [cấp lại](#cấp-và-xoay-token) và kiểm tra trước khi khởi động lại.

## Dừng cả bot

1. `vink-app principal suspend "$BOT" "Tạm dừng để xử lý sự cố"`. Kiểm `suspended` trong
   `vink-app bot list`. Dừng mọi máy gửi của bot. Token hợp lệ ở cổng mở phải gặp `403 principal_suspended`.
   Nếu không xác minh được đình chỉ, đóng cổng App và dừng duyệt bài của bot cho tới khi xác minh được.
2. **Giữ ca đang chờ và bài đã công khai.** Báo cả Moderator và Admin. Mọi lần duyệt đăng mới bị chặn
   (`409 author_suspended`), vẫn có thể từ chối hoặc thu hồi. Đọc lại hàng chờ và Reader để kiểm những giao dịch
   đã commit trước khi đình chỉ. Đóng cổng hoặc thu hồi token riêng lẻ không thay thế bước 1.
3. Đình chỉ không thu hồi token. Kiểm kê mọi máy, thu hồi từng ID có nguy cơ và thay bí mật trước khi mở.
   `vink-identity automation subject disable "$SUBJECT"` **vĩnh viễn**, chỉ dành cho chủ thể ngừng hẳn.
4. Khi đã xử lý nguyên nhân và được phép mở lại, chạy `vink-app principal reinstate "$BOT"`.
   Kiểm `active` trong danh sách, token còn hiệu lực đọc được `200` khi cổng mở.
   Kiểm lại bài và ca. **Không tự đăng hay đăng lại.** Người đủ quyền tiếp tục xét đúng bản chờ ở mức đã lưu.

## Thu hồi một bài

Dùng phiên **người** có quyền, qua chức năng thu hồi của kiểm duyệt hoặc API Product của Moderator.
Không dùng token bot. Với Admin, dùng phiên và host Staff riêng cùng tiền tố `/api/v1/staff`
theo [hợp đồng](../../../services/vink-app/contracts/http/v1/catalog.toml).
Trên Product, đặt `W=/api/v1/moderation/works/{work_id}` với đúng UUID.

1. Gọi `GET $W/post-review`. Đối chiếu đúng bản công khai. Lấy nguyên `expected_revision_id` và
   `expected_decision_version` [từ phản hồi](../../../services/vink-app/contracts/http/v1/fixtures/moderation.work.post_review.json).
2. Gọi `POST $W/unpublish` với hai trường trên, `reason_kind` bằng `policy` và `reason` ghi rõ lý do
   chính sách. Dùng `Origin` ứng với phiên. Nếu `409`, đọc lại, không gửi lặp sang bản mới.
3. Kiểm `200` cùng mã bản, `GET /api/v1/works/{work_id}/reader` trả `review_withdrawn`, bản công khai
   không còn được phát. Kiểm riêng ca của bản nộp khác, kể cả ca Admin mà Moderator không được xem.
   [Quyền và mức duyệt](../moderation/README.md#mod-17) vẫn áp dụng khi bot bị đình chỉ.

## Tạo và kiểm tra bot

Theo [lệnh Identity](../../../services/vink-identity/README.md#token-automation) và
[lệnh hồ sơ App](bot-accounts.md#7-lệnh-vận-hành-tài-khoản-bot), chạy lần lượt và ghi ID sau từng lệnh.

```sh
vink-identity automation subject create "Máy biên tập thử"
# Ghi UUID trước “subject created” vào SUBJECT.
vink-app bot create "$SUBJECT" "Cánh Thư"
# Ghi UUID sau “created bot” vào BOT.
vink-app bot list
```

Danh sách phải có cùng cặp principal và subject, đúng bút danh, handle, ảnh `-` và `active`.
Nếu mất kết quả tạo bot, tra danh sách trước. Chạy lại `bot create` với cùng subject trả bot cũ.
Không tạo subject thứ hai để thử lại. Kiểm loại `bot` và nhãn **Bot** trong danh sách thành viên Vink Admin.

Đổi hồ sơ khi cần. Mỗi lần lưu phải thấy `saved bot`, phiên bản và handle cũ. **Ảnh là tùy chọn.**
Bỏ qua thì dùng chữ cái theo bút danh. Muốn đặt ảnh, chọn ID từ
[13 mẫu Robot văn chương](https://github.com/loveoverflowcom/vink/pull/1302), ví dụ Cánh Thư dưới đây.
Thành viên cũng chọn được ảnh này. Kiểm lại cột ảnh bằng `bot list`.

```sh
vink-app bot rename "$BOT" "Thư Xanh"
vink-app bot bio "$BOT" "Nhóm vận hành thử. Có người duyệt từng bài."
vink-app bot avatar "$BOT" robot-canh-thu
# Chỉ khi muốn trở về chữ cái
vink-app bot avatar "$BOT" none
```

## Cấp và xoay token

1. Kiểm danh sách trước. Mỗi bot giữ tối đa hai token hiệu lực. `vink-identity automation token issue "$SUBJECT" "Máy A"`
   cấp mặc định 30 ngày. Để chọn hạn, thêm `--days 1` đến `--days 90`. Lệnh chỉ in giá trị một lần kèm
   `token id` và `expires at`. Chuyển ngay vào kho bí mật. Mất stdout thì tra danh sách theo nhãn riêng và giờ cấp,
   thu hồi ID vừa tạo rồi cấp lại. Không thể đọc lại giá trị. Nếu không xác định được ID, xử lý như lộ token.
2. `vink-identity automation token list "$SUBJECT"` phải có ID mới `active` đúng hạn. Lên lịch nhắc trước
   **7 ngày** theo hạn trả về, nhắc ngay nếu ngắn hơn, có người trực cuối tuần. Không tự gia hạn.
3. Khi xoay định kỳ, giữ token đang dùng, cấp `vink-identity automation token issue "$SUBJECT" "Máy B" --days 30`.
   Nếu đã đủ hai, lệnh thoát `2`. Tra máy và lần dùng theo `token_id` trước khi thu hồi ID thừa. Nếu không còn
   suất an toàn thì lên lịch dừng máy trước khi xoay.
4. Cho chương trình dùng token mới gọi `GET /api/v1/auth/session/account` bằng header `Authorization` theo phương thức `Bearer` ([lệnh thử kín](../../../infra/production/cloudflare-edge.md#thử-token-bot-qua-edge)),
   không cookie. Đối chiếu `200`, `Cache-Control: no-store`, `account_kind=bot`, `principal_id` và
   `automation.token_expires_at` đúng với lần cấp. Kiểm `automation token verified` ở Identity theo ID mới.
5. Chuyển mọi máy sang token mới, chạy `vink-identity automation token revoke "$OLD_ID"` rồi liệt kê lại.
   Chỉ kết thúc khi ID cũ `revoked`, thử cũ `401`, mới `200` và đã cập nhật sổ. Hai ID còn `active` ngoài
   cửa sổ xoay cần đối soát ngay. Nếu mất phản hồi, đọc lại danh sách trước khi cấp hay thu hồi tiếp.

## Tín hiệu ca trực

Dùng bộ theo dõi bên ngoài của người vận hành. Đọc danh sách khi máy ngừng chạy, đọc ngữ cảnh và mã lỗi
trong bộ nhớ khi máy đang chạy. Đây là phép đo cần thu, không phải bốn cảnh báo cài sẵn trong App.
Mỗi lượt chỉ ghi giờ UTC, tên tín hiệu, số lượng, mã kết quả và ID vận hành khi cần.
Không ghi header, mạng, địa chỉ, nguyên phản hồi, tên bài hay bản nháp.

| Tín hiệu | Đọc và xử lý |
| --- | --- |
| Hạn | Mỗi ngày đếm token `active` có `expires at` trừ giờ UTC hiện tại ≤ 7 ngày. Kiểm cả hai ID, đối chiếu `token_expires_at` của máy chạy. Nhắc người giữ và xoay trước hạn. |
| Từ chối | So `hits` của các cửa sổ 15 phút đã trọn với mức thường lệ. Tăng đột biến hoặc log `automation request refused: ceiling` thì tra lịch xoay và nguồn gửi, dừng retry. Bộ đếm có trần, không đếm mọi `401` khi cổng đóng. Tách lỗi phụ thuộc `503`. |
| Hạn mức | Đếm `429 bot_daily_submission_limit` và `409 bot_pending_submission_limit` theo mã, so `new_works_remaining_today` và `pending_reviews/max_pending_reviews` trong `automation`. Tôn trọng `Retry-After` hoặc chờ có chỗ. [Đổi token không làm mới hạn mức](bot-accounts.md#4-hạn-mức). |
| Tuổi ca | Theo dõi số ca mở và số giây từ lúc tạo ca lâu nhất. Khi vượt thời gian trực đã thống nhất hoặc tăng qua các ca trực, báo hàng chờ đúng cấp, kiểm đình chỉ. Không duyệt thay, không hạ cấp. |

Hai truy vấn chỉ đọc trên **App** cho người vận hành có quyền. Gom số theo cửa sổ, không cộng lại các mẫu
của cùng cửa sổ. Lỗi truy vấn là mất tín hiệu, không phải hàng chờ rỗng.

```sql
SELECT window_start, sum(hits) AS denied
FROM auth_rate_limits
WHERE bucket = 'automation.rejected' AND window_start >= now() - interval '1 day'
GROUP BY window_start ORDER BY window_start DESC;

SELECT count(*) AS open_cases,
       floor(extract(epoch FROM now() - min(c.created_at))) AS oldest_seconds
FROM moderation_cases c JOIN principals p ON p.id = c.target_work_owner
WHERE p.kind = 'bot' AND c.subject_kind = 'work_revision'
  AND c.state IN ('queued', 'claimed', 'escalated');
```

Trong cụm thử, cấp token 7 ngày, gửi vài yêu cầu sai có tiền tố `vink_a1_` khi cổng mở, nộp hai tác phẩm
khác nhau cùng ngày và để ca đầu chờ. So kết quả hai truy vấn trước và sau. Chỉ lưu số tổng hợp của
bốn phép đo. Quét log ngay tại máy bằng phép kiểm **không in dòng khớp** với tiền tố token, giá trị thử,
cookie và dấu nhận dạng nháp ngẫu nhiên. Nếu có khớp, cách ly log, thu hồi bí mật liên quan và dừng bàn giao.
