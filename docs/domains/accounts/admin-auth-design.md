# LayoutSpec · Vink Admin · Xác thực và truy cập

## R3 · Đăng nhập và xác thực lại (#1359)

Ngày 28/12/2026 lúc 13:35:52 ICT, chủ sản phẩm trả lời “Duyệt thiết kế R3 đúng digest trên”
cho [thư mục 07](https://drive.google.com/drive/folders/1CUPRkhT3xpqUlAo6zWqfvW5PkhCOlFJ5),
SHA-256 `3965bb18f02b171aba189db2b334cf6742b4286d0e0782142ecf5b1b2f9f6b33`.
Đã đối chiếu danh sách tên và SHA-256 của bảy WebP theo [#1359](https://github.com/loveoverflowcom/vink/issues/1359).
Duyệt này chỉ áp dụng cho bộ trên. Quyết định sản phẩm xem [USER-08@r3](../../decisions/proposals/account/USER-08.r3.toml).

- [07-07](https://drive.google.com/file/d/1acazFnxUKW12YELcW1j56EttComl2-dw/view) thay bước mật khẩu của D0.
  “Đăng nhập quản trị” có trường Email với biểu tượng thư và trường Mật khẩu có nút hiện/ẩn.
  Nhãn luôn hiện. Tab qua hai trường, nút hiện mật khẩu và “Tiếp tục”. Chấp nhận tự điền và
  định danh cũ trong thời gian chuyển. Sai thông tin hiện “Email hoặc mật khẩu không đúng.”
- [05-03](https://drive.google.com/file/d/1kYktfNLvEPt0DgqjvAjc33KmakOIXtg6/view) là ảnh đối chiếu
  cho hộp thoại của [#1353](https://github.com/loveoverflowcom/vink/issues/1353). Giữ tên việc,
  ảnh đại diện, bút danh và địa chỉ công khai. Thiếu dữ liệu thì dùng chữ cái đầu và bỏ địa chỉ.
  Focus vào Mật khẩu. Enter gửi mã, Escape hủy việc. Sai mật khẩu giữ hộp mở, xóa ô và báo
  “Mật khẩu chưa đúng.” Hết phiên mở đăng nhập đầy đủ, giữ việc và bản nháp cho đúng Admin.
  Đăng nhập bằng người khác hủy việc đang chờ và bỏ bản nháp cũ.
- Sau khi xác nhận hậu quả thu hồi ghế cuối, trang riêng hiển thị đúng Admin và việc thu hồi.
  Chỉ nhập mật khẩu rồi mã email. Phần gợi ý tự điền ở cả hai nơi không gửi định danh.
- [Đặc tả R3](https://drive.google.com/file/d/1nFDWh9F3n7P5pdkdKeRtFVltT22Rg7Dc/view) và
  ba màn trên được đối chiếu ở 390 và 1280 px, sáng và tối, chữ 100% và 200%.

## Trang đăng nhập không có stepper

Chủ sản phẩm chọn “Làm bản bỏ stepper” ngày 29/12/2026 sau khi xem mockup hai hướng. Lựa chọn này
thay stepper, thương hiệu và vị trí giờ hết hạn của 07-07 và D0 trên trang đăng nhập:

- Trang không có chỉ báo bước. Tiêu đề nêu bước hiện tại. Bước mã trượt vào từ phải, Quay lại
  trượt ngược chiều. Giảm chuyển động thì đổi bước không có hiệu ứng.
- Thương hiệu gồm biểu tượng, chữ “Vink”, rồi chip “Admin”.
- Giờ hết hạn nằm ngay dưới sáu vạch mã.
- Trang thu hồi ghế cuối giữ stepper, số của bước chưa tới dùng nền tonal.

## Hộp thoại xác thực lại

Chủ sản phẩm chốt mockup bản 2 ngày 29/12/2026, sau khi yêu cầu phân cấp rõ hơn giữa tiêu đề, mô tả và
các khối bên dưới. Bản này thay phần trình bày của 05-03; các hành vi của 05-03 ở trên giữ nguyên.

- **Phần đầu** — tiêu đề nêu bước, mô tả cách 8px ngay dưới. Mô tả nêu việc đang chờ bằng chữ đậm,
  hoặc lý do hỏi lại khi không có việc nào chờ. Không có thanh tiến trình.
- **Phần nhập** — cách phần đầu 32px ở cả hai bước. Khối tài khoản trên nền `surface-container-high`,
  rồi ô mật khẩu Underline cách 20px. Khi hộp thoại rộng tối đa 12rem, ảnh đại diện nằm trên
  tên để có đủ chỗ đọc khi tăng cỡ chữ. Ở bước mã, giờ hết hạn cách sáu vạch 8px.
- **Hành động** — căn phải, cách ô nhập 32px. Bước mật khẩu có Hủy và Tiếp tục. Bước mã có Quay lại và
  nút mang tên việc hoặc “Xác nhận” khi mở từ Hệ thống. Escape hủy ở mọi bước.
- **Chuyển bước** — cả tiêu đề và nội dung trượt ngang: bước mã vào từ phải, quay lại vào từ trái, báo
  hết hạn chỉ hiện dần. Giảm chuyển động thì không có hiệu ứng.
- Rộng tối đa 27rem trên nền `surface-container-low`. Chữ cái đầu trong khối tài khoản dùng màu `primary`.

## D0 r4 · Nguồn gốc

[#951](https://github.com/loveoverflowcom/vink/issues/951) được duyệt tại
[PR #961](https://github.com/loveoverflowcom/vink/pull/961).
Bộ Admin R2 [#914](https://github.com/loveoverflowcom/vink/issues/914) giữ phạm vi duyệt riêng.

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
  - **D0.A.1 · Đăng nhập hoặc hết phiên** — tiêu đề của bước căn trái, rồi thông báo. Trường nhập và nhãn căn trái. CTA bước 1 phủ hàng. Bước 2 có hai nút ngang nhau.
  - **D0.A.2 · Đang kiểm tra** — loading + thông báo trạng thái, không hiển thị form.
  - **D0.A.3 · Mất quyền** — lý do ngắn và Đăng xuất. Giữ thông báo riêng khi đã thu hồi
    ghế cuối.
  - **D0.A.4 · Chưa xác minh được** — lý do ngắn và Thử lại phép đọc phiên.
- **D0.B · Xác thực lại** — dialog lấy tiêu đề làm tên truy cập và dòng mô tả làm mô tả truy cập. Trường
  nhập căn trái, nhóm nút căn phải và xuống dòng khi cần. Chỉ hỏi mật khẩu rồi mã email.
  Shell giữ việc đang chờ. [Bố cục](#hộp-thoại-xác-thực-lại)

## Trạng thái và tương tác

| Vùng | Trình bày | Tương tác |
| --- | --- | --- |
| Bước mật khẩu | Trang có tiêu đề “Đăng nhập quản trị”; Underline với nhãn cố định, Mail và Lock, công tắc Hiện/Ẩn mật khẩu | Tab theo thứ tự trường → nút hiện mật khẩu → nhóm hành động. Enter xác nhận chủ động. Thiếu trường dùng lỗi tại chỗ; 401 dùng lỗi chung “Email hoặc mật khẩu không đúng.” |
| Bước mã | Trang và hộp thoại có tiêu đề “Nhập mã email”. Mã email là một input numeric, sáu vạch chia đều. Hạn lấy từ `expires_at`, hiển thị giờ địa phương HH:mm dưới ô mã nếu hợp lệ | Focus chuyển vào mã khi bước mở. Một điểm Tab, dán mã, tự điền, sửa/chọn bằng hành vi native. Mã sai hiện lỗi gắn vào trường. Khi mã hết hạn, trang quay về mật khẩu. Hộp thoại báo “Mã đã hết hạn” và cho chọn “Lấy mã mới” để về bước mật khẩu. Quay lại xóa mã và hạn; không có gửi lại mã độc lập. |
| Pending / lỗi kết nối | CTA “Đang gửi…”. Lỗi 429 dùng thời gian server khi có. Lỗi mạng, challenge đóng và mất quyền có thông báo riêng | Chặn submit trùng. Giá trị gửi đọc từ input native khi submit; chặn giữa composition. Khi chuyển bước hoặc rời form, xóa giá trị bí mật. Không tự thử lại mutation. |
| Cổng phiên / dialog | Cổng hết phiên dùng lại form và thông báo. Dialog dùng chung label và lỗi, không có chỉ báo bước | Dialog giữ trap focus của UI System; Hủy/Escape bỏ intent. Rời route hoặc mất quyền gỡ dialog cùng dữ liệu riêng. Sau xác thực chỉ chuyển intent cùng principal qua hàng rào hiện hữu. |

## Kích thước và đối chiếu

- Artboard 1440/390, sáng và tối. Ở bước mật khẩu, tiêu đề căn trái theo 07-07. Cột giữ padding ngang tối thiểu 16px. Ở 320/390,
  dùng vùng cuộn tự nhiên và căn đầu theo block để bàn phím không đẩy đầu form ra khỏi
  vùng nhìn. Ở 834/1440, căn giữa khi chiều cao đủ.
- Ở trang thu hồi ghế cuối, stepper dùng đường nối 32px và khoảng icon–chữ 8px ở kích thước thường. Giữ thứ tự
  và bề rộng khi đổi bước. Nhãn có thể xuống dòng ở chữ 200%.
- Hai CTA bước mã chia đều ở trang, cho phép nhãn xuống dòng. Sáu vị trí mã chia đều
  trong một hàng, mỗi vị trí cao tối thiểu 48px. Ô hiện mật khẩu có focus riêng.
- Dùng token theme cho nét nghỉ 1px, focus 2px và lỗi có chữ. Đối chiếu trên nền thật
  với ngưỡng chữ 4,5:1, nét và icon có nghĩa 3:1. Kiểm light/dark, forced colors,
  giảm chuyển động, 100/150/200%, focus và chữ 200% độc lập với ảnh.
- Mở capture app ở đúng trạng thái, theme và kích thước. Kiểm quyền bằng phản hồi
  và đọc lại phiên thật. Ghi riêng DOM mô phỏng, IME, bàn phím thiết bị và autofill native.
