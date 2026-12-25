# Kiểm kê hành động Auth trên Product Web · #625, #699

[LayoutSpec Auth](password-authentication-design.md) sở hữu quy ước trình bày. Lát cắt này áp dụng
quy ước ấy ở các caller Product Web. Thẩm quyền phiên và thứ tự đăng ký theo
[D-05](authentication-authority.md), [Auth Web](web-authentication.md) và ACC-03.
Hình thức biểu tượng thuộc LayoutSpec, nên công việc này không thêm bản ghi quyết định TOML.

| Host và trạng thái | Đích trong DOM và owner | Thay đổi hoặc trạng thái đã đối chiếu |
| --- | --- | --- |
| `/toi`, Reader/Nhận xét và Reader/Lưu bài, khách có gate | `GuestAuth` → `GuestPassword`: `#password-login-submit`, `#use-registration`, `#password-login-retry` | Filled submit, Text thử lại và Text chuyển đăng ký không có icon (R3.3). Filled submit chừa sẵn chỗ cho MicroArc khi pending. |
| Cùng host, gửi mã và xác minh tài khoản mới | `RegistrationForm`: `#registration-send`, `#registration-resend`, `#use-password`; `GuestPassword`: `#password-register-submit` | Mail cho gửi mã, Check cho xác minh, PersonAdd cho tạo tài khoản. Ở bước 2, Đổi (EditOutline) cạnh email và Gửi lại (Mail) cạnh hạn mã dùng Tonal. `AuthAccountSwitch` dùng Tonal ở bước này và Text ở bước 1, bước 3 và Login. |
| Cùng host, đăng nhập email | `EmailSignIn`: `#sign-in-send`, `#sign-in-complete`, `#sign-in-resend`, `#use-password`; `GuestPassword`: `#use-email-code` | Nút yêu cầu mã và submit mã không có icon (R3.3). Dùng mã email dùng Mail. Dùng mật khẩu có Key ở bước địa chỉ, chỉ có nhãn ở bước mã. Gửi lại cạnh hạn mã và Đổi (EditOutline) cạnh email dùng Tonal. Đổi email đưa về bước nhập địa chỉ. |
| `/toi`, active, cần bút danh hoặc suspended | `SignedInSettings` và `AccountHub` → `SignOut`, `#sign-out` | Dùng Logout thay Close. Text ở Cài đặt, Tonal khi tạm khóa hoặc khi mở mục Tài khoản ngoài form bút danh. Một MicroArc thay glyph khi chờ. Kiểm tra phiên và quản lý/xóa tài khoản là các thao tác riêng. |
| Shell mọi route, rộng/hẹp/modal/bar | `AccountLink`, `a[data-destination=me]` | Đăng nhập + Login khi gate mở, Tài khoản + PersonOutline khi đóng, avatar sau xác nhận. Tên AX có ở rail thu gọn và `aria-current` tiếp tục theo route. |
| Bàn viết, khách hoặc liên kết sâu; lỗi tải bản thảo khi hết phiên | `DeskAccess` hoặc adapter lỗi, `#desk-sign-in` | Login trên anchor Filled hoặc Standalone với đích `next` hiện có. Khi gate đóng chỉ có Khám phá. Đặt bút danh, Mở Tài khoản khi bị tạm khóa và Kiểm tra lại phiên giữ mục đích riêng. |
| Khám phá Đang theo dõi, URL trực tiếp của khách, phiên thiếu bút danh hoặc hết phiên | Không có đích auth trong vùng kết quả (#704) | URL được thay bằng Tất cả công khai; Đăng nhập chỉ ở `AccountLink`, Hoàn tất bút danh ở `/toi`. Thành viên bị hạn chế quyền feed chỉ thấy Mở Tài khoản. |
| Hồ sơ tác giả và Theo dõi | `ProfileActionRegion`, `#follow-sign-in`; hồ sơ riêng `OwnProfileHost` | Theo dõi là anchor intent có đích quay lại hồ sơ, rồi dùng form Auth chung. Cần bút danh hiện hành động tương ứng. Hồ sơ riêng dùng Mở Tài khoản khi thiếu scope; không công khai overlay. |
| Reader, Nhận xét và Đã lưu | `#save-work`, `#root-composer-send`, `#reply-composer-…-send`, `#reader-auth`, saved profile | CTA mở overlay vẫn là Lưu hoặc Gửi. Form Login trong overlay dùng cùng owner, còn Close vẫn đóng overlay. Không tự chạy ý định sau khi xác thực. Tắt đăng nhập giữ các lý do chặn; phần Đã lưu riêng phụ thuộc scope. |
| Khôi phục mật khẩu khi gate hợp lệ | `RecoveryForm`: `#recovery-complete`, `#recovery-back` | Đặt lại mật khẩu giữ Lock vì là thao tác mật khẩu; Quay về đăng nhập dùng Login. Field mật khẩu giữ Lock. |
| Các guard còn lại | Inbox `.vk-notif-empty`, Desk review status, lỗi xuất bản và nhận xét, thông báo phiên | Mở Tài khoản là liên kết hỗ trợ, còn chỉ dẫn và tiêu đề là nội dung đọc. Không thêm CTA vào các trạng thái này. Biểu tượng trạng thái (EmptyState, Gửi khi đóng đăng nhập) giữ Lock vì mô tả trạng thái khóa, không phải hành động đăng nhập. |

Người dùng guest, expired, suspended và cần bút danh có nhánh riêng ở các owner nói trên.
`AuthEntry` không dựng form cho guest khi deployment đóng sign-in. Reset có đường riêng theo [owner recovery](password-recovery.md), mặc định đóng theo gate App/Identity; không cấp mật khẩu đầu tiên cho tài khoản chỉ dùng mã. Không suy production đã mở. Shared Button và Link
theo [UIS-02](../../../packages/ui-system/shared/components.md), pending theo UIS-03 từ #624.
Icon Login, Logout và Key đến từ đúng pin của [catalog](../../../packages/ui-system/shared/icons.json) và được
sinh cho cả Rust lẫn Kotlin.

