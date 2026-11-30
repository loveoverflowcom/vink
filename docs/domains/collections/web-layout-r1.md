# LayoutSpec R1 · Bộ sưu tập trên Web

**DESIGN_PROPOSED · `fidelity: NO_APPROVED_REFERENCE`**

Tác giả tổ chức tác phẩm từ Bàn viết. Độc giả tìm bộ trên Hồ sơ hoặc dưới bài
đang đọc. Quy tắc nghiệp vụ theo [Q1–Q9](specification.md) và
[HTTP v1](../../../services/vink-app/contracts/http/v1/collections.md). Baseline
`4e777e64d96fa404c80e74c7a8168485d4f1e06b`, issue
[#696](https://github.com/loveoverflowcom/vink/issues/696).

## Cây vùng và trạng thái

| Vùng | Thứ tự đọc và hành động |
| --- | --- |
| PROFILE-COL | Sau tác phẩm công khai, H2 Bộ sưu tập, danh sách tên liên kết, mô tả nếu có, số tác phẩm đọc được và điều khiển phân trang. Hồ sơ hiện trạng thái rỗng hoặc thử lại nếu cần. |
| DESK-COL | Lối vào trên Bàn viết. Trang quản lý có H1, liên kết về Bàn viết, danh sách bộ và form tạo. Bộ được chọn có tên, mô tả, trạng thái và thao tác quyền đọc, thứ tự tác phẩm, chọn tác phẩm của mình và xác nhận xóa. |
| COLLECTION | H1 tên đã duyệt, mô tả nếu có, số tác phẩm thực sự đọc được, danh sách theo thứ tự tác giả và phân trang. Rỗng hợp lệ vẫn có H1 và số 0. ID thiếu hoặc không còn đọc được dùng trang Không tìm thấy. |
| READER-COL | Sau nội dung đọc, trước Nhận xét. Nếu có context đã được App xác nhận, hiện liên kết về bộ, vị trí và Bài trước/Bài sau theo tập đã lọc. Reader độc lập chỉ hiện bộ liên quan đọc được. Reader tiếp tục ở dạng độc lập nếu context không có, đã đóng hoặc lỗi. |

## Tương tác

- Mỗi nút lên/xuống có tên đầy đủ theo tác phẩm và giữ thứ tự Tab tự nhiên.
  Kéo thả trên thiết bị hỗ trợ dùng cùng phép đổi thứ tự. Nút lên/xuống phục vụ
  bàn phím và cảm ứng. Chỉ trình bày thứ tự mới sau khi App xác nhận.
- Các phần Bàn viết theo phạm vi phiên đã xác nhận. Khi phiên đổi, form và danh
  sách riêng cùng rời cây. Lỗi ghi giữ nội dung nhập. Retry mất phản hồi gửi lại
  đúng payload và khóa. Xung đột yêu cầu đọc lại trước lần ghi mới.
- Bản mới mặc định Chỉ mình tôi. Nhãn phân biệt yêu cầu công khai, chờ kiểm duyệt,
  đã có kết luận, bị từ chối và có thể thử lại. Sửa metadata rút projection đã
  duyệt và yêu cầu gửi lại. Chỉ App/Moderation xác nhận quyền công khai.
- Vùng công khai đọc qua projection cùng hợp đồng SSR và browser, `no-store`.
  Revalidation thay kết quả bằng projection hiện hành và bỏ link cũ khi quyền
  bị thu hồi. Phân trang công khai dùng liên kết đọc được khi tắt JavaScript.
  Cursor opaque cũ cho quay về trang đầu.

## Màn hẹp, chủ đề và bất biến

Dùng token và controls của [hệ thiết kế Web](../../design-system/application-layout.md).
Tên dài và nút xuống dòng. Danh sách và form xếp dọc; vùng Reader giữ measure
hiện hành. Mục kiểm gồm 320/390 CSS px và desktop, light/dark, chữ 100%/150%,
stress 200%, thứ tự Tab, tên truy cập, focus, kéo thả và nút cảm ứng. Các thao tác
không phụ thuộc chuyển động. Form giữ nguyên input khi trạng thái thay đổi để
bảo toàn IME. Luồng Collections giữ nguyên nội dung, publication và session
của Reader/Editor. Tên, mô tả và số đếm tạo toàn bộ nhận diện của bộ.
