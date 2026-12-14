# Tôi · Đăng nhập và đăng ký (AUTH-PASSWORD-WEB-01)

**Intent.** Tạo tài khoản mới để viết, trở lại đúng Bàn viết, hoặc đăng nhập bằng mã email. Tên đăng nhập chỉ dùng để xác thực; bút danh vẫn là tên công khai.
Mỗi bước cho thấy một việc chính có thể làm ngay.

**References.** [Auth Web R2](https://drive.google.com/drive/folders/1FqKCK6Z3Znej_RYehYFE66v5qd5OQjL9) là mốc Web **đã duyệt** ngày 19/11/2026 cho khách và bút danh ([#327](https://github.com/loveoverflowcom/vink/issues/327)). Ba ảnh: đăng nhập mobile tối, bút danh mobile sáng, đăng nhập desktop sáng. Đây là thiết kế, không phải ảnh trình duyệt hay bằng chứng phiên. Phần tài khoản đang hoạt động và Giao diện kế thừa Tôi R5; dùng [FloatingTonal](../../../packages/ui-system/shared/components.md) và [quy tắc phản hồi](../../design-system/state-and-feedback.md).

**Hierarchy · R3.1.** Chủ sản phẩm duyệt bố cục hành động ngày 27/11/2026 trong
[issue #559](https://github.com/loveoverflowcom/vink/issues/559). [HTML preview R3.1](https://drive.google.com/file/d/1PC5meJCs_J_5ig3jwaZT-OEP6RzSAUY3/view)
minh họa thứ tự và khoảng cách. Trường và surface của R3 ngày 26/11 được giữ theo
[PR #571](https://github.com/loveoverflowcom/vink/pull/571). Product dùng logo, font và màu Vink.
Trang `/toi` giữ rail/thanh dưới. Thứ tự đọc cũng là thứ tự form:

```text
#page-account / #account-session
  .vk-auth-entry             vùng phẳng, không có thẻ trạng thái khách
    V-pen → tiêu đề          Đăng nhập / Tạo tài khoản / Đăng nhập bằng email / Chọn bút danh
    #password-login          Tên đăng nhập → Mật khẩu (hiện/ẩn) → Đăng nhập (Filled)
                             Dùng mã email (Tonal, thư) → Chưa có tài khoản? Tạo tài khoản (Text)
    #registration-email      Email → Gửi mã xác minh (Filled)
    #password-register       Email / Đổi email → Mã xác minh → Hạn mã / Gửi lại mã
                             Tên đăng nhập → Mật khẩu → Tạo tài khoản (Filled)
                             Đã có tài khoản? Đăng nhập (Text)
    #sign-in-email           Email → Gửi mã đăng nhập (Filled) → Dùng mật khẩu (Tonal, khóa)
    #sign-in-code            Mã → Đăng nhập → Gửi lại mã / Dùng email khác → Dùng mật khẩu
    #pen-name-form           chỉ khi máy chủ yêu cầu: Bút danh + trợ giúp → Lưu bút danh
  Đã hoạt động               Quyền riêng tư → Email chỉ đọc → Giao diện → Đăng xuất → Xóa tài khoản
```

**Responsive.** Cột form căn giữa phần nội dung, tối đa 24rem, lề mobile 20px tại 390px.
Logo và tiêu đề Be Vietnam Pro 600 căn giữa. Form cách tiêu đề hoặc lời dẫn Reader `space-8` (32 px ở cỡ mặc định). Nhãn cố định phía trên, vùng nhập cao ít nhất 56 px và rộng hết cột. Hai trường liền nhau cách nhau `space-6`, xa hơn khoảng từ nhãn tới chữ của chính trường đó.
Nút chính cách trường cuối hoặc dòng hướng dẫn, báo lỗi bên dưới trường `space-6` (24 px).
Nút Filled và Tonal cùng trục, mỗi nút một hàng toàn chiều rộng, cao ít nhất 48 px. Nhóm hành
động chính dùng khe `space-2` (8 px ở cỡ chữ mặc định). Hàng chuyển tài khoản cách hành động cuối
`space-6` (24 px), căn giữa, có thể xuống dòng và giữ đích bấm tối thiểu 48 px chiều cao.
Hai trường mật khẩu khách dùng biểu tượng người/khóa và nút hiện/ẩn riêng ở cuối ô mật khẩu.
Từ đăng ký, chọn Đăng nhập để về Login rồi chọn Dùng mã email khi cần.
Từ [#576](https://github.com/loveoverflowcom/vink/issues/576), vùng Auth chỉ trình bày các tác vụ
đăng nhập, tạo tài khoản và bút danh hiện có. Khi chọn bút danh, mở mục Tài khoản ngoài form để đăng xuất.
Cuộn theo trang; ở 200% ưu tiên reflow, lỗi và hành động tới được bằng bàn phím.

**Biểu tượng hành động · R5 (#625, #699).** Key (chìa khóa) đứng trước Đăng nhập, bao gồm gửi mật khẩu/mã,
chuyển từ đăng ký về đăng nhập, thử đăng nhập lại, Dùng mật khẩu, Quay về đăng nhập và các liên kết
thực sự yêu cầu đăng nhập. PersonAdd đứng trước Tạo tài khoản ở cả nút chuyển mode Text và nút submit
Filled sau xác minh. Mail dành cho dùng mã email, gửi và gửi lại mã. Đăng xuất dùng Logout
trên hàng Text ở Cài đặt và nút Tonal khi cần bút danh hoặc phiên bị tạm khóa. NavItem dùng Key
khi nhãn là Đăng nhập, biểu tượng tài khoản khi gate đóng và avatar khi có phiên đã xác nhận.
Lock chỉ còn cho field mật khẩu (dạng `LockOutline`, cùng kiểu nét với `PersonOutline`), đổi/đặt lại mật khẩu, quyền riêng tư và biểu tượng trạng thái khóa.
Liên kết giữ đích thật và các thao tác mở trong thẻ mới của trình duyệt.
Nút gửi và đăng xuất dùng MicroArc của UIS-03 trong ô leading `size.icon-sm`. Khe `space-2`,
tọa độ nút và nhãn giữ ổn định khi chờ với sai số đo tối đa 1 CSS px. Trang Tài khoản giữ chỗ cho
thanh cuộn dọc khi ghi chú chờ gửi lại mã thay đổi chiều cao trang. Ghi chú pending liên kết
bằng `aria-describedby`; reduced motion hiển thị arc tĩnh. Nút mở Auth từ một ý định như
Gửi, Lưu hoặc Theo dõi giữ vai trò và biểu tượng của ý định đó.

**Trường nhập · R6.** Đăng nhập, hai bước đăng ký, mã email, khôi phục và bút danh
dùng chung `FieldVariant::Underline` với màn đăng nhập Admin. Vùng nhập trong suốt.
Đường đáy chạy suốt chiều rộng, dày 1 px khi nghỉ và 2 px màu primary khi focus.
Lỗi dùng đường đáy màu error kèm lời giải thích liên kết với input. Nhãn nằm trên
dòng nhập ở cả trạng thái trống, có chữ và tự điền. Đường đáy và icon đạt ít nhất
3:1 trên nền trang hoặc dialog, chữ đạt 4,5:1. Nút hiện mật khẩu có focus riêng.
Trong forced colors, trình duyệt dùng màu hệ thống cho đường đáy và dấu focus.
[Phạm vi R6, #952](https://github.com/loveoverflowcom/vink/issues/952)

Trường xác nhận trong [luồng xóa tài khoản](account-deletion-design.md) tiếp tục dùng
`AuthTonal` theo [#848](https://github.com/loveoverflowcom/vink/issues/848).
Spinner giữ chỗ trong nút đang gửi, có trạng thái truy cập. Lỗi tên đăng nhập, mật khẩu
hoặc mã nằm tại trường; sai thông tin đăng nhập dùng một câu chung trong form. Thao tác chưa rõ
kết quả có đường kiểm tra phiên/trạng thái. `Retry-After` có một dòng đếm ngược dưới nút, hết giờ không tự gửi.

**Đăng ký và mã email.** Bước hoàn tất đăng ký dùng khoảng cách 16 px sau tiêu đề,
giữa tên đăng nhập và mật khẩu và trước nút chính. Hàng chuyển tài khoản cách nút chính 20 px ở cỡ mặc định.
Chỉ hiện hướng dẫn cho trường có lỗi. Đổi email mở trường trống và bỏ đếm ngược cục bộ
của lượt cũ. Giới hạn từ máy chủ vẫn áp dụng. Khi chờ, nút Gửi lại mã hiển thị số giây.
Mã sai còn lượt cho sửa ngay. Nếu phiên xác minh đã đóng, khóa ô mã, chuyển focus tới
Lấy mã mới và giữ đường đăng nhập. Phản hồi chung không xác nhận email đã đăng ký.

Đăng ký và đăng nhập bằng email dùng OtpField gồm sáu vị trí có gạch chân riêng và một input
cho bàn phím, tự điền, chọn chữ và dán cả mã. Bỏ khoảng trắng khi dán, giữ số 0 đầu.
Không áp dụng thay đổi này cho khôi phục mật khẩu hoặc xóa tài khoản.

**Interaction và accessibility.** `GuestAuth` dùng chung cho `/toi` và Reader. Nút Text và
Tonal đổi mode tới đích xác định, đưa focus tới ô đầu. Các mode cùng một URL.
Refresh nền giữ focus và chữ khi phiên không đổi. Nhãn HTML và mô tả nối với trường; nút hiện/ẩn có tên
và trạng thái nhấn, không submit; click khi đang nhập giữ focus/selection, bàn phím giữ focus ở
nút. Enter gửi đúng form ngoài composition; paste và giá trị do autofill điền được đọc từ input.
Không autosubmit mã. Disclosure ở ngay trong trang, không tạo modal hoặc chiếm Escape/Back.
Gửi lại mã giữ bước hoàn tất và tên đăng nhập. Khi phản hồi có thể đã đổi proof, xóa mã cũ
và yêu cầu xác nhận lần xin mã kế tiếp. Rời bước xóa mã và mật khẩu; request đã đi vẫn
cần đối soát với máy chủ. Thời điểm hiển thị chỉ để tham khảo, Identity quyết định mã còn hợp lệ.

**Invariants và Compare.** Dùng Chrome ở 320/390/834/1440 CSS px, sáng/tối theo hệ thống
và cỡ chữ 100%/150% theo CSS Product, thêm lượt stress 200% bằng ghi đè cỡ chữ gốc.
Cảnh khách 150% dùng fixture áp dụng `data-text="150"` trên CSS Product. Kiểm tràn ngang, thứ tự focus,
nhãn, lỗi, hành động và tải font Be Vietnam Pro. Thành viên chỉnh Giao diện trong
[Cài đặt của Tôi](../../design-system/appearance-preferences.md).
Đối chiếu vị trí và phân cấp khi mở ảnh viewport; ảnh không thay kiểm focus, motion hoặc lưu dữ
liệu. [Auth Web](web-authentication.md#kiểm-chứng) giữ bảng kiểm, artifact và giới hạn.

