# Ngày giờ trên Product Web

Quy ước trình bày của [#619](https://github.com/loveoverflowcom/vink/issues/619) áp dụng cho tiếng Việt. `Timestamp` nằm trong `packages/ui-system/patterns/leptos/src/timestamp.rs`. [vink-intl](../../packages/vink-intl/src/lib.rs) sở hữu parser và formatter thuần. Giá trị đầu vào là instant RFC 3339 có offset. HTML ban đầu và lần hydrate đầu dùng cùng nhãn UTC. Sau mount, Web lấy múi giờ của thiết bị và giữ chuỗi gốc trong `time[datetime]`. Mốc lỗi có nhãn “Thời gian không hợp lệ”. Projection thiếu mốc đầu công khai chỉ hiện metadata còn lại.

| Vị trí | Dữ kiện | Nhãn thường |
| --- | --- | --- |
| Reader, Nhận xét | `published_at` của bản đang đọc, `created_at` của nhận xét | Tương đối rồi ngày lịch |
| Bàn viết | Mốc chính: `first_published_at` (chỉ mốc `exact`, như Khám phá), thiếu thì `created_at`. Mốc phụ: `updated_at` khi còn bản nháp và muộn hơn mốc chính | “Đăng” hoặc “Tạo” + nhãn tương đối viết thường, màu chữ chính; rồi “· Sửa …”, màu phụ. Dưới 60 giây là “Vừa đăng”, “Vừa tạo”, “Vừa sửa”. Nhãn có giờ ghi “Đăng lúc …”. Không suy ngày đăng từ bản sửa hay con trỏ cũ. Server chưa trả hai ngày: còn nháp thì chỉ “Sửa …”, không còn nháp thì `updated_at` là ngày tạo. Mốc lỗi giữ “Thời gian không hợp lệ”, không kèm động từ ([#1421](https://github.com/loveoverflowcom/vink/issues/1421)) |
| Khám phá, Đang theo dõi, tác phẩm trên hồ sơ | `first_published_at` từ projection, kể cả legacy có mốc | Ngày/tháng/năm để so các lần công khai đầu qua nhiều năm |
| Bài đọc được trong Đã lưu (danh sách và xem trước trong Tài khoản) | `published_at` của bản đang phục vụ, như Reader | Tương đối rồi ngày lịch, không kèm nhãn “Đã lưu” |
| Bài ẩn và bài đã xóa có trang thay thế trong Đã lưu (cả hai nơi) | `first_published_at` có nguồn `exact`. Mốc của con trỏ cũ (`legacy`) không chứng minh lần đầu | Giờ:phút, ngày/tháng/năm, không nhãn chữ (mô tả truy cập vẫn gọi “Đăng lần đầu”), bỏ khi không rõ mốc |
| Đọc gần đây | `opened_at` của lượt đọc | “Đọc” + nhãn tương đối viết thường, sau bút danh ở cuối thẻ |
| Chuông, Inbox | `updated_at` của rollup và `revision_created_at` nếu có | Tương đối cho sự kiện, ngày lịch tạo bản chụp |
| Chi tiết/lịch sử kiểm duyệt ([R8](../domains/publication/moderation-ux-r8.md)) | `decided_at` dưới tên người phản hồi, và ở mỗi hàng “Các lần trước”. Chưa có quyết định thì không hiện giờ. | “Phản hồi lúc HH:MM · DD/MM/YYYY”. Hàng cũ không có quyết định dùng `created_at`, trình đọc màn hình nghe “Tạo lúc”. Không dùng nhãn “Thời điểm chụp bản / quyết định”. |
| Bản đã gửi | `revision.created_at` của bản đang đọc | “Tạo lúc …”, giờ:phút, ngày/tháng/năm |
| Lượt xem | `counted_since` | Ngày báo cáo dd/mm/yyyy tại Asia/Ho_Chi_Minh theo VIEW-09/12 |
| Auth | `expires_at` của challenge | Hạn giờ:phút địa phương. Timer giây điều khiển resend/hết hạn thuộc form |
| Cache, Retry-After, retention, timeouts | Instant kỹ thuật hoặc duration | Chủ sở hữu hiện hành. Dữ kiện ngày thuần giữ nguyên ngày |

**Nhãn tương đối.** Thời điểm tương lai hiện giờ và ngày tuyệt đối. Với quá khứ, dưới 60 giây hiện “Vừa xong”, dưới 60 phút hiện số phút tròn. Sau đó, nếu cùng ngày lịch thì hiện số giờ tròn. Ngày liền trước hiện “Hôm qua”, cách 2–6 ngày hiện số ngày. Từ 7 ngày, ghi ngày/tháng và thêm năm khi khác năm. Thứ tự này giữ “15 phút trước” khi vừa qua nửa đêm và đổi một sự kiện cách hai giờ thành “Hôm qua” nếu đã sang ngày. Ngày địa phương của từng instant dùng offset tại thời điểm đó, kể cả ngày DST dài 23 hoặc 25 giờ.

**Thời điểm chính xác.** Dưới tên tác giả và ở màn chi tiết có giờ gạch dưới, dùng Enter/Space hoặc chạm để xem giây, ngày, offset và tên múi giờ. Escape thu lại tại cùng vị trí. Từ [#724](https://github.com/loveoverflowcom/vink/issues/724), danh sách luôn giữ nhãn ngắn. Mỗi mốc hợp lệ có `time[datetime]`, tiêu đề và mô tả truy cập cho đúng sự kiện. Link Thông báo tham chiếu mô tả của giờ cập nhật và giờ bản gửi nếu có. Các đích mở tác phẩm, hồ sơ hoặc quyết định giữ nguyên. Nhãn xuống dòng ở bề rộng hẹp và chữ lớn.

**Vòng đời.** Một đồng hồ tại gốc App phát nhịp phút khi tab hiển thị. Nếu mốc cần hiển thị mới hơn nhịp gần nhất, Web đọc lại giờ thiết bị trước khi xác định đó có phải mốc tương lai hay không. Nhờ vậy, khi quay về Bàn viết ngay sau khi lưu, tác phẩm vừa cập nhật hiện “Vừa xong” như khi tải lại. Nhãn đang hiển thị có thể chậm tối đa một nhịp. Khi tab trở lại, App đọc ngay giờ và timezone. Formatter Intl dùng locale vi-VN và được tái sử dụng theo zone. Đồng hồ chỉ cấp tín hiệu hiển thị. Inbox gắn key vào dữ kiện hàng và chèn tiêu đề nhóm riêng để đổi ngày trong khi link giữ focus và thứ tự từ server. Các trạng thái tải, xác nhận Seen/Read, cursor, cache và editor có vòng đời riêng.

**Quyết định.** Đây là quy ước #619 với delta #724 về giờ chính xác theo từng hàng và delta #999 (R8, `VDR-AUTHOR-REVIEW-R8@r1` `PENDING`) cho nhãn giờ kiểm duyệt. DQ-05 của #410 vẫn OPEN trong hồ sơ quyết định. Mốc đầu công khai từ DQ-08 và ngày báo cáo Lượt xem có ý nghĩa riêng. Registry TOML không cần thay đổi.
