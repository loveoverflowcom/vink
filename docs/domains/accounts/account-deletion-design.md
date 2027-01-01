# LayoutSpec · Xóa tài khoản · R6

Nguồn nghiệp vụ [#297 · DEL-01–08](https://github.com/loveoverflowcom/vink/issues/297). Hướng Quiet Lavender của Tài khoản, `NO_APPROVED_REFERENCE`.

[#605](https://github.com/loveoverflowcom/vink/issues/605) thay vị trí điểm vào của r1;
[#718](https://github.com/loveoverflowcom/vink/issues/718) chuyển điểm vào của thành viên.
Thành viên Active chọn **Xóa tài khoản** trong [Quản lý tài khoản](account-profile-design.md#layoutspec),
không còn hàng xóa cạnh Đăng xuất. Người đã đăng xuất mở trực tiếp `/settings/account/delete` hoặc
chọn **Hỗ trợ quản lý tài khoản** trong Quản lý tài khoản. Auth khách không có hàng hỗ trợ này
([#848](https://github.com/loveoverflowcom/vink/issues/848)). Khi bị đình chỉ, liên kết hỗ trợ
vẫn có trong trang Tài khoản. Các lối vào dẫn tới nút mở xác nhận riêng. Back
về Quản lý tài khoản khi phiên Active, về `/me` trong các trường hợp khác. Trang Login, Register,
OTP, Chọn bút danh và Auth trong Reader không dựng biểu mẫu xóa. Đường dẫn trực tiếp không cấp phiên.

### Popup xác nhận

Chủ sản phẩm duyệt [mockup popup](https://claude.ai/artifact/7uATk4NquJniotXp29KGcK) ngày 31/12/2026, thay form nằm thẳng trên trang.

- Trang chỉ có nút **Xóa tài khoản**: Tonal, icon `warning` ở đầu. Màu lỗi để dành cho **Xóa vĩnh viễn**.
- Bấm nút mở `Dialog` theo thẻ đăng nhập: rộng tối đa 440px, góc 28px, nền `surface-container-low`, lề 32px, dưới 760px còn 24px trên dưới và 20px hai bên.
- Thứ tự đọc: tiêu đề → cảnh báo → **Dùng mật khẩu** | **Dùng mã email** → ô nhập `Underline` → **Xóa vĩnh viễn** → **Hủy**.
  **Hủy** dùng Tonal. Các nút rộng hết khung, cao từ 48px. Phóng chữ thì popup tự cuộn.
- **Hủy** hoặc Escape đóng popup, xóa phần đã nhập và trả focus về nút mở. Bấm ra ngoài không đóng. Khi đang gửi, popup không đóng.
- Khi có tín hiệu đổi phiên, xóa mật khẩu và mã ngay, khóa ô nhập cho tới khi xác nhận được phiên. Nếu đọc phiên lỗi, popup vẫn mở với **Kiểm tra lại phiên**, **Hủy** và Escape. Chỉ quay lại tab kiểm tra nền thì giữ nội dung đang nhập.
- Khi có mã thao tác, popup đóng trước khi focus vào kết quả trên trang. Nếu mất phản hồi và kiểm tra trả về `409 challenge_closed`, hiện “Vink chưa tìm thấy yêu cầu xóa này.” Giữ mã để **Kiểm tra kết quả**. **Bắt đầu lại** bỏ mã trong trang và trở về nút mở, không gửi thêm lệnh xóa hay hủy yêu cầu cũ.
- Khi phóng chữ, chừa đủ lề cho viền focus của cả hai nút chọn cách xác minh.

Biểu mẫu báo rõ dữ liệu tác phẩm bị xóa vĩnh viễn (“Tác phẩm và bản nháp sẽ bị xóa. Bạn sẽ đăng xuất trên mọi thiết bị. Không thể khôi phục.”). Người dùng chọn mật khẩu hoặc mã email đã xác minh. Theo [USER-08@r3](../../decisions/proposals/account/USER-08.r3.toml) ([#1357](https://github.com/loveoverflowcom/vink/issues/1357), [#1358](https://github.com/loveoverflowcom/vink/issues/1358)), người đang có phiên chỉ nhập **Mật khẩu** (sai mật khẩu hiện “Mật khẩu chưa đúng.” tại trường); khách chưa đăng nhập nhập **Email** và **Mật khẩu** (vẫn nhận tên đăng nhập cũ không gợi ý, sai hiện “Email hoặc mật khẩu không đúng.”). Nếu phiên hết hạn giữa chừng, biểu mẫu mở thêm ô Email kèm “Phiên đã hết. Nhập thêm email để tiếp tục.” và chưa xóa gì. Mã dùng địa chỉ email, nút gửi mã và trường mã một lần ở bước sau. **Xóa vĩnh viễn** là nút xác nhận cuối cùng. **Hủy** đóng popup và trả focus về nút mở. Pending khóa submit và cho công nghệ hỗ trợ biết tiến độ. Lỗi để người dùng sửa thông tin hoặc xin mã mới. Sau khi tiếp nhận, làm mới trạng thái phiên và báo kết quả ngay trong vùng quản lý xóa, kể cả sau khi phiên đã thành khách.

Reader dùng vùng thay thế hiện có với nhãn bài đã xóa, không in tiêu đề cũ, tên hay liên kết tác giả. Bình luận hợp lệ giữ quy tắc của [Social r2](../social-graph/social-profile-design.md).
