# Địa chỉ tác giả trong Chỉnh hồ sơ · #480

Delta Web ngày 24/11/2026 dựa trên [Social R2 §3](social-profile-design.md#handle) và
[Lavender R3](../../design-system/lavender-palette.md). Chủ sản phẩm yêu cầu “Phần này nên để chung
trong chỉnh sửa tôi / thông tin cá nhân chứ? Không cần 1 màn riêng”.
[Nguồn yêu cầu](https://github.com/loveoverflowcom/vink/issues/480) và
[proposal r2](../../decisions/proposals/social-graph/VDR-SOCIAL-GRAPH.r2.toml) (`PENDING`).
Mốc UI mới chưa có ảnh app được duyệt.

- `#dia-chi-tac-gia` dưới Bút danh và Giới thiệu, theo mockup C1 chủ sản phẩm chọn ngày 25/12/2026.
  Hàng không có nền. Tiêu đề “Liên kết” dùng cỡ nhãn của hai ô trên. Dòng dưới là @handle dạng link và
  nút bút có tên “Đổi liên kết”, đặt sát nhau từ lề đầu dòng; tên dài xuống dòng, nút bút giữ chỗ.
- Mở @handle bằng chuột hay bàn phím đều mở trang tác giả ở tab mới. Rời ô hoặc mở link không gửi
  lệnh lưu. Tab gốc giữ cả hai nháp. Nút ✓ hoặc phím tắt (Enter ở Bút danh, Ctrl + Enter ở Giới thiệu)
  chỉ lưu ô được xác nhận, giữ nguyên nháp còn lại. Tên gợi ý đã mở được trang công khai, vì vậy
  link hiện cả trước khi xác nhận và hàng không nhắc “chưa thiết lập”. Số lượt nằm trong hộp thoại.
- Hết lượt thì bỏ nút bút và hiện “Đã hết lượt đổi.” Có tên cũ thì thêm “Liên kết cũ (n)”. Lệnh chưa rõ
  kết quả đổi nút bút thành nút chữ “Kiểm tra kết quả”. Nếu tải lỗi, Thử lại chỉ tác động hàng này.
- Một `Dialog` M3 “Đổi liên kết” cho setup/đổi, có tên trường, địa chỉ dạng @, quyết định quota/liên kết cũ
  và hành động xác nhận. Lần đầu dùng “Dùng tên này” và nói rõ không tính vào 2 lượt đổi. Form dialog là
  anh em của form Chỉnh hồ sơ. Hủy, Escape và Back trả focus về nút đang hiện (bút hoặc
  “Kiểm tra kết quả”) hoặc hàng nếu hết lượt. IME chưa commit thì Enter không gửi.
- Chọn CHOICE-01 A. Controller Handle riêng sử dụng `profile_scope` của form, không thay nháp Profile.
  Refresh Handle sau Profile ACK và khi nhận thông báo thay đổi từ tab khác. Receipt và lần đọc
  riêng xác nhận địa chỉ/quota trước khi bỏ pending. Chỉ gửi lại đúng payload sau khi chưa tìm thấy receipt.
- Chọn CHOICE-02 A. `/toi/dia-chi` trả 301 no-store tới `/me/edit#dia-chi-tac-gia`,
  router cũng replace tới đích khi điều hướng được hydrate. Chính chủ thấy hàng có focus khi
  đến bằng fragment nếu chưa chọn control khác. Khách dùng đường Tài khoản của Chỉnh hồ sơ.
- Provider giữ nguyên version, quota, CAS, quyền và `/@handle`. Lưu hồ sơ dùng version khác
  với đổi địa chỉ. Giữ token Lavender R3 và thành phần chung.

Kiểm chứng qua `cargo xtask verify quick` và `cargo xtask verify web --scenario password`.
