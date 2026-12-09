# LayoutSpec · Vink Admin D0 · Xác thực và truy cập · r4

**Trạng thái** `DESIGN_PROPOSED / NO_APPROVED_REFERENCE`. Hướng triển khai theo
[#951](https://github.com/loveoverflowcom/vink/issues/951). Chữ ký cho đúng revision và
digest đang chờ. Bộ Admin R2 [#914](https://github.com/loveoverflowcom/vink/issues/914)
giữ phạm vi duyệt riêng.

**Nguồn** [Bộ r4 trên Drive](https://drive.google.com/drive/folders/1psKbSRCDoKT3legliJ5dU5STdEoGEbB6) ·
[FILE-MAP có digest từng artboard](https://docs.google.com/document/d/1fXEJKesb33xx1HbK1ADrGf5s0satvhKL/edit) ·
[source canvas](https://drive.google.com/file/d/1SO2yKqnPdqlSs8CdYQGfJR32PwFdtbRe/view),
SHA-256 `936ee8345e56c2a2fb5041e03a6b4c81c1e40d3de882220e7b961704ac7da7ef`.
Canvas đối chiếu `8cc76816`, baseline triển khai `f03e7916`. Ảnh 01–07, 11–17 và
bảng 20–21 dùng dữ liệu mẫu. [Hợp đồng phiên Staff](staff-session.md#3-hợp-đồng)
quyết định quyền và vòng đời. [#952](https://github.com/loveoverflowcom/vink/issues/952)
sở hữu áp dụng recipe Underline ở Product Web.

## Cây vùng

- **D0.A · Cổng Staff** — main trên nền phẳng, cột giữa tối đa 26rem (gồm padding desktop). Thương hiệu Vink Admin
  ở trên, không có điều hướng nghiệp vụ. Các trạng thái cổng căn giữa trong cùng cột.
  Khung rộng dùng panel không viền, khung hẹp dùng nền phẳng.
  - **D0.A.1 · Đăng nhập hoặc hết phiên** — chỉ báo hai bước căn giữa trước tiêu đề và thông
    báo. Trường nhập và nhãn căn trái. CTA bước 1 phủ hàng. Bước 2 có hai nút ngang nhau.
  - **D0.A.2 · Đang kiểm tra** — loading + thông báo trạng thái, không hiển thị form.
  - **D0.A.3 · Mất quyền** — lý do ngắn và Đăng xuất. Giữ thông báo riêng khi đã thu hồi
    ghế cuối.
  - **D0.A.4 · Chưa xác minh được** — lý do ngắn và Thử lại phép đọc phiên.
- **D0.B · Xác thực lại** — dialog có tên truy cập, chỉ báo hai bước ở giữa; tiêu đề, hỗ trợ
  và trường nhập căn trái. Nhóm Quay lại, Hủy, Xác nhận căn phải và xuống dòng khi cần.
  Dùng cùng form Staff với D0.A.1; intent vẫn do shell sở hữu. `Dialog` giữ tiêu đề
  và câu hướng dẫn native trước stepper để giữ ngữ nghĩa và focus của primitive.

## Trạng thái và tương tác

| Vùng | Trình bày | Tương tác |
| --- | --- | --- |
| Bước mật khẩu | Chỉ báo “1 Mật khẩu — 2 Mã email”; Underline với nhãn cố định, Person và Lock, công tắc Hiện/Ẩn mật khẩu | Tab theo thứ tự trường → nút hiện mật khẩu → nhóm hành động. Enter xác nhận chủ động. Thiếu trường dùng lỗi tại chỗ; 401 dùng lỗi chung “Sai tên đăng nhập hoặc mật khẩu.” |
| Bước mã | Bước trước hiện dấu kiểm, bước hiện tại có `aria-current="step"`. Mã email là một input numeric, sáu vạch chia đều. Hạn lấy từ `expires_at`, hiển thị giờ địa phương HH:mm nếu hợp lệ | Focus chuyển vào mã khi bước mở. Một điểm Tab, dán mã, tự điền, sửa/chọn bằng hành vi native. Mã sai hiện lỗi gắn vào trường. Challenge đóng đưa về mật khẩu. Quay lại xóa mã và hạn; không có gửi lại mã độc lập. |
| Pending / lỗi kết nối | CTA “Đang gửi…”. Lỗi 429 dùng thời gian server khi có. Lỗi mạng, challenge đóng và mất quyền có thông báo riêng | Chặn submit trùng. Giá trị gửi đọc từ input native khi submit; chặn giữa composition. Khi chuyển bước hoặc rời form, xóa giá trị bí mật. Không tự thử lại mutation. |
| Cổng phiên / dialog | Cổng hết phiên dùng lại form và thông báo. Dialog dùng chung label, lỗi và chỉ báo | Dialog giữ trap focus của UI System; Hủy/Escape bỏ intent. Rời route hoặc mất quyền gỡ dialog cùng dữ liệu riêng. Sau xác thực chỉ chuyển intent cùng principal qua hàng rào hiện hữu. |

## Kích thước và đối chiếu

- Artboard 1440/390, sáng và tối. Cột giữ padding ngang tối thiểu 16px. Ở 320/390,
  dùng vùng cuộn tự nhiên và căn đầu theo block để bàn phím không đẩy đầu form ra khỏi
  vùng nhìn. Ở 834/1440, căn giữa khi chiều cao đủ.
- Stepper dùng đường nối 32px và khoảng icon–chữ 8px ở kích thước thường. Giữ thứ tự
  và bề rộng khi đổi bước. Nhãn có thể xuống dòng ở chữ 200%.
- Hai CTA bước mã chia đều ở trang, cho phép nhãn xuống dòng. Sáu vị trí mã chia đều
  trong một hàng, mỗi vị trí cao tối thiểu 48px. Ô hiện mật khẩu có focus riêng.
- Dùng token theme cho nét nghỉ 1px, focus 2px và lỗi có chữ. Đối chiếu trên nền thật
  với ngưỡng chữ 4,5:1, nét và icon có nghĩa 3:1. Kiểm light/dark, forced colors,
  giảm chuyển động, 100/150/200%, focus và chữ 200% độc lập với ảnh.
- Mở capture app ở đúng trạng thái, theme và kích thước. Kiểm quyền bằng phản hồi
  và đọc lại phiên thật. Ghi riêng DOM mô phỏng, IME, bàn phím thiết bị và autofill native.
