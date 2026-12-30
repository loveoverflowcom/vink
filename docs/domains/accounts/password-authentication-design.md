# Tôi · Đăng nhập và đăng ký (AUTH-PASSWORD-WEB-01)

**Intent.** Tạo tài khoản mới để viết, trở lại đúng Bàn viết, hoặc đăng nhập bằng mã email. Email dùng để đăng nhập; bút danh và `@handle` là tên công khai.
Mỗi bước cho thấy một việc chính có thể làm ngay.

**Triển khai (#1358).** [USER-08@r3](../../decisions/proposals/account/USER-08.r3.toml) và [VDR-AUTH-REGISTRATION-FLOW@r3](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml)
(`PRODUCT_CONFIRMED`, 26/12/2026) bỏ tên đăng nhập: màn đăng nhập dùng Email và Mật khẩu (`#password-login-email`,
`inputmode="email"`, `autocomplete="username"`, vẫn nhận tên cũ không kèm gợi ý), bước 3 là “Tạo mật khẩu” chỉ có
mật khẩu kèm `<input type="email" autocomplete="username" readonly>` ẩn cho trình quản lý mật khẩu. Bộ ảnh 07
(`DESIGN_PROPOSED`) chờ chủ sản phẩm duyệt đúng digest. Xem kết quả từng kịch bản và phần còn phải thử tay tại [PR #1473](https://github.com/loveoverflowcom/vink/pull/1473).

**References.** [Auth Web R2](https://drive.google.com/drive/folders/1FqKCK6Z3Znej_RYehYFE66v5qd5OQjL9) là mốc Web **đã duyệt** ngày 19/11/2026 cho khách và bút danh ([#327](https://github.com/loveoverflowcom/vink/issues/327)). Ba ảnh: đăng nhập mobile tối, bút danh mobile sáng, đăng nhập desktop sáng. Đây là thiết kế, không phải ảnh trình duyệt hay bằng chứng phiên. Phần tài khoản đang hoạt động và Giao diện kế thừa Tôi R5; dùng [FloatingTonal](../../../packages/ui-system/shared/components.md) và [quy tắc phản hồi](../../design-system/state-and-feedback.md).

**Hierarchy · R3.3.** Chủ sản phẩm duyệt giao diện R3.3 ngày 22/12/2026 tại
[issue #1240](https://github.com/loveoverflowcom/vink/issues/1240#issuecomment-7949313193).
Bố cục thẻ, vạch tiến độ, quy tắc icon, nút Google và mười trạng thái Google nằm tại
[google-sign-in-design.md](google-sign-in-design.md) — bản đó thay các quy tắc cũ của R3.1/R5 về
icon nút chính/câu chuyển, dòng chữ `Bước 1/3`, form phẳng 24rem/lề 20px và nút phụ ở bước nhập mã.
Product dùng logo, font và màu Vink. Trang `/me` giữ rail/thanh dưới. Thứ tự đọc cũng là thứ tự form:

```text
#page-account / #account-session
  #auth-card / .vk-auth-entry  thẻ 440px (đệm 32px, bo 28px) trên màn rộng; cột phẳng 400px (lề 16px) trên màn hẹp
    (3 vạch tiến độ 40×6px, tên đọc "Bước N trên 3") → hàng logo Vink và tiêu đề
                             Đăng nhập / Tạo tài khoản / Xác minh email / Tạo mật khẩu /
                             Đăng nhập bằng email / Bạn muốn mọi người gọi mình là gì?
    #password-login          Email (icon Mail, inputmode="email", autocomplete="username") → Mật khẩu (hiện/ẩn) → [Quên mật khẩu?] → Đăng nhập (Filled, không icon)
                             vạch "hoặc" → #auth-alternatives [Tiếp tục với Google (chỉ /me khi khả dụng) · Dùng mã email (Mail)]
                             → Chưa có tài khoản? Tạo tài khoản (Text, không icon)
    #registration-email      (Bước 1 trên 3) Email → Gửi mã xác minh (Filled, không icon)
                             [vạch "hoặc" → Tiếp tục với Google khi /me và khả dụng]
                             Đã có tài khoản? Đăng nhập (Text, không icon)
    #registration-verify     (Bước 2 trên 3) Email / Đổi → Mã xác minh (OtpField 6 số) →
                             Hạn mã / Gửi lại (Tonal) → Xác minh (Filled, không icon)
                             (Nếu email đã có tài khoản sau khi chứng minh hộp thư: dẫn sang Đăng nhập / Dùng mã email)
                             Đã có tài khoản? Đăng nhập (Text, không icon)
    #password-register       (Bước 3 trên 3) Email / Đổi → [input email ẩn cho trình quản lý mật khẩu] → Mật khẩu (10–128 ký tự) →
                             [Khối #registration-reverify khi phiên đăng ký 30 phút hết hạn:
                              Xác minh lại email → email đã che → Gửi mã mới → OtpField → Xác minh] →
                             Tạo tài khoản (Filled, không icon)
                             Đã có tài khoản? Đăng nhập (Text, không icon)
    #sign-in-email           Email → Gửi mã đăng nhập (Filled, không icon) → Dùng mật khẩu (Tonal, khóa)
    #sign-in-code            Email / Đổi → Mã → Hạn mã / Gửi lại → Đăng nhập (Filled, không icon) → Dùng mật khẩu (Tonal)
                             (Với email mới trên deployment bật mật khẩu: chuyển sang #password-register Bước 3 trên 3)
    #google-confirm          chỉ khi google=confirm, không có vạch tiến độ, không hiện email:
                             Mã 6 chữ số (OtpField) → Xác minh (Filled, không icon) → Dùng cách khác (Text)
    #pen-name-form           chỉ khi máy chủ yêu cầu (`needs_principal`), KHÔNG hiện vạch tiến độ:
                             Họ tên hoặc bút danh + trợ giúp → Tiếp tục (Filled, không icon)
  Đã hoạt động               Quyền riêng tư → Quản lý tài khoản → Giao diện → Thông báo → Đăng xuất
```

**Responsive.** Trên màn rộng (≥ 760px), `#auth-card` rộng 440px, đệm 32px, bo 28px, neo gần mép trên
(cách mép trên 24px sau phần đệm trang) để bật/tắt Google và chuyển bước không làm xê dịch ô nhập hay nút Đăng nhập.
Trên màn hẹp (< 760px), cột phẳng tối đa 400px, lề hai bên 16px, nằm thẳng trên nền trang.
Logo Vink trong suốt nằm bên trái tiêu đề Be Vietnam Pro 600, cả cụm căn giữa. Form cách tiêu đề hoặc lời dẫn Reader `space-8` (32 px ở cỡ mặc định). Nhãn cố định phía trên, vùng nhập cao ít nhất 56 px và rộng hết cột. Hai trường liền nhau cách nhau 20 px, xa hơn khoảng từ nhãn tới chữ của chính trường đó.
Nút chính cách trường cuối hoặc dòng hướng dẫn, báo lỗi bên dưới trường `space-6` (24 px).
Nút Filled cao tối thiểu 48 px, nút Tonal phương thức phụ cao tối thiểu 44 px, cùng trục và rộng hết cột. Nhóm nút phụ dùng khe `space-2` (8 px ở cỡ chữ mặc định). Hàng chuyển tài khoản cách hành động cuối `space-6` (24 px), căn giữa, có thể xuống dòng và giữ đích bấm tối thiểu 48 px chiều cao.
Hai trường đăng nhập khách dùng biểu tượng thư/khóa và nút hiện/ẩn riêng ở cuối ô mật khẩu; bước 3 đăng ký chỉ còn ô mật khẩu có biểu tượng khóa.
Từ đăng ký, chọn Đăng nhập để về Login rồi chọn Dùng mã email khi cần.
Từ [#576](https://github.com/loveoverflowcom/vink/issues/576), vùng Auth chỉ trình bày các tác vụ
đăng nhập, tạo tài khoản và bút danh hiện có. Khi chọn bút danh, mở mục Tài khoản ngoài form để đăng xuất.
Cuộn theo trang; ở 200% ưu tiên reflow, lỗi và hành động tới được bằng bàn phím.

**Hai bước nhập mã có bố cục riêng.** Nút *Đổi* (tên truy cập *Đổi email*, biểu tượng bút)
đặt cạnh địa chỉ. Dưới ô mã và lỗi, nút *Gửi lại* kèm số giây chờ đặt cạnh thời hạn.
Hai nút Tonal không viền có nền cao tối thiểu 28 px và vùng bấm cao tối thiểu 44 px.
Khi thiếu chỗ, nút xuống dòng sau thông tin tương ứng. Thứ tự Tab theo thứ tự đọc.
Nút chính chiếm cả cột, cao tối thiểu 48 px. Ở bước xác minh đăng ký, hành động phụ là dòng chuyển
căn giữa *Đã có tài khoản? Đăng nhập* (kiểu Text, không icon). Ở bước đăng nhập bằng mã, nút *Dùng mật khẩu*
giữ kiểu Tonal căn giữa, không lặp icon chìa khóa ở nút chính.

**Biểu tượng hành động · R3.3 (thay quy tắc icon của R5 trên màn Đăng nhập/Đăng ký).**
Theo [R3.3 phần A và D](google-sign-in-design.md), nút chính (`Filled`), câu chuyển tài khoản (`Text`)
và liên kết pháp lý của màn đăng nhập, đăng ký **không còn icon** (bỏ chìa khóa trước Đăng nhập,
người có dấu cộng trước Tạo tài khoản, phong bì trước nút gửi mã ở các nút chính và câu chuyển).
Icon chỉ giữ lại nơi giúp nhận diện: ô nhập (`Mail`, `LockOutline`), phương thức đăng nhập phụ
(`Mail` cho Dùng mã email, chữ G bốn màu chuẩn trên nền trắng tròn cho Tiếp tục với Google, `Key` cho
Dùng mật khẩu ở bước nhập email), nút Đổi/Gửi lại, hàng danh sách và tiêu đề mục.
Đăng xuất dùng `Logout` trên hàng Text ở Cài đặt và nút Tonal khi cần bút danh hoặc phiên bị tạm khóa.
NavItem dùng `Login` khi nhãn là Đăng nhập, biểu tượng tài khoản khi gate đóng và avatar khi có phiên đã xác nhận.
Liên kết Đăng nhập ở Bàn viết, bản nháp, bản đã gửi và nút Quay về đăng nhập cũng dùng `Login`; `Key` chỉ dành cho
mật khẩu, mã xác thực và phương thức đăng nhập.
Liên kết giữ đích thật và các thao tác mở trong thẻ mới của trình duyệt.
Nút chính chừa sẵn chỗ vòng chờ để bề rộng nút và vị trí nhãn giữ ổn định khi pending (sai số ≤ 1 CSS px).
Trang Tài khoản giữ chỗ cho thanh cuộn dọc khi ghi chú chờ gửi lại mã thay đổi chiều cao trang. Ghi chú pending liên kết
bằng `aria-describedby`; reduced motion hiển thị arc tĩnh. Nút mở Auth từ một ý định như
Gửi, Lưu hoặc Theo dõi giữ vai trò và biểu tượng của ý định đó.

**Trường nhập · R6.** Đăng nhập, ba bước đăng ký, mã email, khôi phục và bút danh
dùng chung `FieldVariant::Underline` với màn đăng nhập Admin. Vùng nhập trong suốt.
Đường đáy chạy suốt chiều rộng, dày 1 px khi nghỉ và 2 px màu primary khi focus.
Lỗi dùng đường đáy màu error kèm lời giải thích liên kết với input. Nhãn nằm trên
dòng nhập ở cả trạng thái trống, có chữ và tự điền. Đường đáy và icon đạt ít nhất
3:1 trên nền trang hoặc dialog, chữ đạt 4,5:1. Nút hiện mật khẩu có focus riêng.
Trong forced colors, trình duyệt dùng màu hệ thống cho đường đáy và dấu focus.
[Phạm vi R6, #952](https://github.com/loveoverflowcom/vink/issues/952)

Trường xác nhận trong [luồng xóa tài khoản](account-deletion-design.md) tiếp tục dùng
`AuthTonal` theo [#848](https://github.com/loveoverflowcom/vink/issues/848).
Spinner giữ chỗ trong nút đang gửi, có trạng thái truy cập. Lỗi email, mật khẩu
hoặc mã nằm tại trường; sai thông tin đăng nhập dùng câu “Email hoặc mật khẩu không đúng.” trong form (xóa ô mật khẩu, giữ email, focus ô mật khẩu). Thao tác chưa rõ
kết quả có đường kiểm tra phiên/trạng thái. `Retry-After` có dòng “Có quá nhiều yêu cầu. Hãy thử lại sau …” kèm đếm ngược, hết giờ không tự gửi.

**Đăng ký 3 bước, xác minh lại tại chỗ và mã email.** [VDR-AUTH-REGISTRATION-FLOW@r3](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml)
(`PRODUCT_CONFIRMED`) giữ các bước và thời hạn của r2, bỏ tên đăng nhập. [Ngoại lệ Google](google-sign-in.md) và [LayoutSpec R3.3](google-sign-in-design.md) áp dụng tại `/me` từ #1244.
Mật khẩu mới dài 10–128 ký tự theo [O-12@r5](../../decisions/proposals/account/O-12.r5.toml)
(`PRODUCT_CONFIRMED`).

- Ba bước đăng ký dùng chung URL `/me` với **ba vạch tiến độ 40 × 6px** (tên đọc `"Bước 1 trên 3"`,
  `"Bước 2 trên 3"`, `"Bước 3 trên 3"`) đặt phía trên hàng logo và tiêu đề, thay dòng chữ `Bước 1/3`.
  Chỉ báo cách tiêu đề `space-2` ở cả `/me` và Reader. Giữ nhịp `space-6` giữa các trường và trước nút chính.
  Màn hoàn thiện hồ sơ (`needs_principal`: *Bạn muốn mọi người gọi mình là gì?*, ô *Họ tên hoặc bút danh*
  với `autocomplete="nickname"`, nút *Tiếp tục*) tách khỏi đăng ký và **không** hiển thị vạch tiến độ.
- **Chống dò email (anti-enumeration):** Bước 1 (*Tạo tài khoản*) luôn phản hồi thống nhất (`202`) dù email đã có
  tài khoản hay chưa. Chỉ sau khi người dùng chứng minh quyền sở hữu hộp thư bằng OTP ở Bước 2 (*Xác minh email*),
  nếu email đã thuộc tài khoản khác thì máy chủ tiêu thụ OTP và giao diện dẫn sang *Đăng nhập* hoặc *Dùng mã email*.
  Nếu email vừa có tài khoản khi tạo hoặc xác minh lại ở Bước 3, hai lựa chọn này thay thế lời dẫn, các trường
  và nút tạo tài khoản. Cả hai bước đặt focus vào *Đăng nhập* và bỏ hàng chuyển tài khoản trùng lặp.
- **Vòng đời tách biệt:** OTP email có hạn 10 phút (tối đa 5 lần thử) và bị tiêu thụ ngay khi xác minh thành công ở
  Bước 2. Máy chủ cấp phiên đăng ký cố định 30 phút (không trượt hạn) gắn riêng với email đã xác minh qua cookie
  `__Host-vink_reg_session` (`Secure; HttpOnly; SameSite=Strict`); phiên đăng nhập chỉ được cấp khi tạo tài khoản
  thành công ở cuối Bước 3.
- **Xác minh lại tại chỗ ở Bước 3:** Nếu phiên đăng ký 30 phút hết hạn trước khi bấm *Tạo tài khoản*, biểu mẫu giữ
  nguyên mật khẩu trong bộ nhớ DOM hiện tại (không ghi xuống `localStorage`, `sessionStorage`, URL
  hay log) và mở khối *Xác minh lại email* (`#registration-reverify`) cùng địa chỉ email đã che và nút *Gửi mã mới*.
  Sau khi xác minh lại thành công, khối này đóng lại và focus quay về nút *Tạo tài khoản* — **không tự động gửi tạo
  tài khoản**.
- **Đổi email và khôi phục:** Đổi email ở Bước 2 hoặc Bước 3 hủy bằng chứng cũ (ở Bước 3 gọi thu hồi phiên đăng ký
  phía server). Trong lúc chờ xác minh mã ở Bước 2, khóa *Đổi email* để phiên vừa được cấp vẫn đi qua bước thu hồi.
  Chỉ xóa dữ liệu tạm và mở lại Bước 1 khi thu hồi thành công. Nếu mất phản hồi,
  giữ nguyên form và cho thử lại. Giới hạn từ máy chủ vẫn áp dụng. Khi chờ, nút *Gửi lại
  mã* hiển thị số giây. Mã sai còn lượt cho sửa ngay; mã đã đóng khóa ô mã và chuyển focus tới *Lấy mã mới*.
- **Tách email đăng nhập và `@handle`:** Email (`ACC-03`, `USER-08@r3`) là riêng tư, không tạo URL công khai. Tên đăng
  nhập cũ cũng không công khai trong thời gian chuyển. Không đăng nhập bằng `@handle`;
  bút danh và `@handle` (`SOC-HDL-01`) thuộc hồ sơ công khai.
- **Đăng nhập bằng mã email:** Giữ 2 bước (*Email* → *OTP*), không cho nhập `@handle` để suy ra email đã che. Trên
  deployment bật mật khẩu (`native`), email chưa có tài khoản sau khi xác minh OTP sẽ được chuyển thẳng sang Bước 3
  (*Tạo mật khẩu*). Dòng dưới email giải thích “Email này chưa có tài khoản Vink. Đặt mật khẩu để tạo tài khoản.”. Tài khoản chỉ dùng
  mã email hiện có tiếp tục đăng nhập bình thường.

Đăng ký (Bước 2 và xác minh lại ở Bước 3) và đăng nhập bằng email dùng `OtpField` gồm sáu vị trí có gạch chân riêng
và một input thật (`autocomplete="one-time-code"`) cho bàn phím, tự điền, chọn chữ và dán cả mã. Bỏ khoảng trắng khi
dán, giữ số 0 đầu. Không áp dụng thay đổi này cho khôi phục mật khẩu hoặc xóa tài khoản.

**Interaction và accessibility.** `GuestAuth` dùng chung cho `/me` và Reader. Nút Text và
Tonal đổi mode tới đích xác định, đưa focus tới ô đầu. Các mode cùng một URL.
Refresh nền giữ focus và chữ khi phiên không đổi. Nhãn HTML và mô tả nối với trường; nút hiện/ẩn có tên
và trạng thái nhấn, không submit; click khi đang nhập giữ focus/selection, bàn phím giữ focus ở
nút. Enter gửi đúng form ngoài composition; paste và giá trị do autofill điền được đọc từ input.
Không autosubmit mã. Disclosure ở ngay trong trang, không tạo modal hoặc chiếm Escape/Back.
Gửi lại mã giữ bước hoàn tất và địa chỉ email. Khi phản hồi có thể đã đổi proof, xóa mã cũ
và yêu cầu xác nhận lần xin mã kế tiếp. Rời bước xóa mã và mật khẩu; request đã đi vẫn
cần đối soát với máy chủ. Thời điểm hiển thị chỉ để tham khảo, Identity quyết định mã còn hợp lệ.

**Invariants và Compare.** Dùng Chrome ở 320/390/834/1440 CSS px, sáng/tối theo hệ thống
và cỡ chữ 100%/125% theo CSS Product, thêm lượt stress 200% bằng ghi đè cỡ chữ gốc.
Cảnh khách 125% dùng fixture áp dụng `data-text="125"` trên CSS Product. Kiểm tràn ngang, thứ tự focus,
nhãn, lỗi, hành động và tải font Be Vietnam Pro. Thành viên chỉnh Giao diện trong
[Cài đặt của Tôi](../../design-system/appearance-preferences.md).
Đối chiếu vị trí và phân cấp khi mở ảnh viewport; ảnh không thay kiểm focus, motion hoặc lưu dữ
liệu. [Auth Web](web-authentication.md#kiểm-chứng) giữ bảng kiểm, artifact và giới hạn.

