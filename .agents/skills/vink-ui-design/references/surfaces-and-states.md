# Bề mặt, vai trò và trạng thái

Gợi ý thiết kế, không khẳng định tính năng đã chạy. Tính năng đang có tra ở
[feature map](../../../../docs/engineering/feature-map.md); yêu cầu và quyết định ở
[bản đồ miền](../../../../docs/domains/README.md). Đối chiếu enum/API thật trước khi viết mapping hay code.

## Lời hứa cần hiện ra trong UI

[Vision](../../../../docs/product/vision.md): Vink giúp người Việt viết đều hơn, được đọc với sự tôn trọng và trưởng thành qua phản hồi: **viết → được đọc → nhận phản
hồi → viết tiếp**. Trọng tâm là bài ngắn và bộ sưu tập cá nhân (`USER-09`). Khách đọc trọn bài công khai; lưu và góp ý
theo quyền tài khoản.

- **Nhật ký là thể loại, riêng tư là quyền truy cập.** Nhóm kín hay link không niêm yết chưa phải chức năng có sẵn.
- **Lưu không phải đăng, được duyệt không tự thành công khai.** Bản đang sửa, snapshot gửi duyệt, quyết định duyệt, ý định
  đăng của tác giả và con trỏ bản công khai là năm thứ khác nhau. Bản công khai cũ vẫn đọc được khi bản mới đang sửa,
  chờ hoặc bị từ chối.
- **Rút bài và dọn dữ liệu là hai trạng thái.** Không gọi là hoàn tất khi mới ẩn thẻ, không hứa xóa bản sao ngoài hệ thống.
- **Nháp riêng không mặc định gửi AI.** Autosave không tạo đồng ý. AI không cấm đăng vì bài chưa hay; provider lỗi không
  thành tự duyệt. Quyết định lỗi hoặc mơ hồ hiện lý do, phiên bản và cách sửa hay khiếu nại theo policy.
- **Đăng nhập hay quyền biên tập không cấp quyền đăng thay tác giả.** Cantos audio cần đồng ý riêng.
- **Tuyển chọn gắn với phiên bản** (Tạp Chí đang `DEFERRED`): bản mới không tự thừa kế lời giới thiệu cũ.
- **Phản hồi tác giả mong muốn** (Chỉ chia sẻ / Muốn nghe cảm nhận / Xin góp ý kỹ thuật) là ngữ cảnh, không miễn trừ quy
  tắc. Không lấy sao, bảng xếp hạng hay “độ chân thành” làm cổng đăng; không tự đặt KPI/SLA.

## Vai trò và ưu tiên

| Vai trò / bề mặt | Nội dung ưu tiên | Hành động chính | Cần tránh |
| --- | --- | --- | --- |
| Tác giả / Bàn viết | Bản đang viết, audience, trạng thái lưu và duyệt từng bản, phản hồi liên quan | Viết tiếp; chọn công khai snapshot | Bảng KPI che bản thảo; báo đã lưu khi server chưa xác nhận |
| Người đọc / Khám phá & Bộ sưu tập | Bài hợp ngữ cảnh, lọc chủ đề gốc/con, Đề xuất / Top 100 hữu hạn, bộ sưu tập cá nhân | Đọc một bài hoặc duyệt bộ sưu tập | Feed dài rỗng, hero quá lớn, xếp hạng bằng sao, lộ tên hay số đếm bộ sưu tập riêng tư |
| Xưởng Viết & Thảo luận | Tác phẩm, loại phản hồi mong muốn, thảo luận hai tầng và ghi nhận văn học | Đọc, ghi nhận, góp ý | Form nhận xét dài bắt buộc, áp lực tích điểm để được đăng |
| Quản trị viên / Kiểm duyệt | Bản hoặc bình luận `NeedsAdmin`, override có lý do, case phản đối (`MOD-09/10`) | Xem đúng revision và quyết định theo authority | AI score thành phán quyết cuối; hứa đã gửi thông báo khi chưa nối kênh |

Suy ra vai trò từ ngữ cảnh trước khi hỏi. Ba không gian không phải ba app. Trang ít nội dung thì tổ chức hữu hạn: lời dẫn,
một tuyển tập nhỏ, CTA đọc/góp ý/viết phù hợp.

## Trạng thái theo nhiệm vụ

| Nhiệm vụ | Cần phân biệt | Cách hiển thị / bước tiếp |
| --- | --- | --- |
| Lưu nháp | Clean, local edits, saving, server saved, failed, conflict, uncertain | Giữ text; thông báo đúng bản; retry hoặc reconcile |
| Gửi để đăng | Draft, snapshot submitted, waiting, needs revision, rejected, approved | Nêu snapshot và ý định tác giả; reason/appeal theo quyền; approved không đổi nhãn thành published |
| Bản công khai | Chưa có; bản cũ còn công khai; bản mới đã thay; withdrawn; tombstone | Nói người đọc đang thấy bản nào; không lộ bản mới riêng tư |
| Phản hồi | Intent, loading, none, pending, sent, failed | Không giả thành công; giữ nội dung và tránh gửi lặp |
| Đọc/khám phá | Loading, useful empty, content, access unavailable, dependency error | Phân biệt lỗi với hết bài |
| Rút bài | Public access closed, cleanup pending/failed/complete | Nêu đúng phạm vi đã hoàn tất |

## Trang đọc và nội dung mẫu

Thứ tự: title, bút danh, metadata hữu ích rồi văn bản. Công cụ lưu/góp ý không chen giữa khổ thơ hay che đoạn đang đọc.
Mẫu tự viết luôn có nhãn:

> [Mẫu] **Chuyện nhỏ ở ngõ chiều mưa** — bút danh **Nguyễn Hoài Thương**
>
> “Mẹ để đèn ngoài hiên,” cô nói, rồi đứng nép sang một bên để chiếc áo mưa khỏi chạm vào tập giấy.

```text
[Mẫu]
Mưa khẽ chạm vào ô cửa nhỏ
Một dòng còn đợi nét mực khô

Chiều đi chậm qua hàng ngói cũ
Tiếng ai về sáng cả trang thơ
```

Thêm chữ hoa có dấu, `Nguyễn`, `tưởng`, `khuỷu`, `ĐẶNG`, tên dài và chuỗi có combining marks. Font render đúng chưa chứng
minh IME.

## Viewport cần thử

Concept chưa có thiết bị chỉ định thì giả định 390px và 1440px; đây không phải thiết bị nghiệm thu đã chốt. Kiểm layout thật
thì thêm khoảng 320px và chữ 200% cho vùng có nguy cơ. Chọn trạng thái xấu nhất liên quan (title dài, lỗi lưu, bàn phím mở,
khổ thơ, danh sách rỗng, nhiều action theo quyền) thay vì mọi tổ hợp, rồi xét quan hệ: toolbar với editor, overlay với
scroll, sticky action với bàn phím, sidebar với bề rộng đọc, focus với dialog. Báo viewport kèm đơn vị, theme và text scale.
