# LayoutSpec · Đăng nhập, đăng ký và Google tại `/me` · R3.3 (#1240, #1244)

**Intent.** Khách đăng nhập bằng mật khẩu (hành động chính), tiếp tục với Google khi máy chủ báo khả dụng, hoặc dùng mã email; nhập mã 6 chữ số khi Google cần xác minh hộp thư; và đi tới màn bút danh (không điền sẵn tên) hoặc đích `next` được phép. Google lỗi hoặc bị hủy vẫn giữ nguyên lối mật khẩu và mã email.

**References.**
- Chủ sản phẩm duyệt R3.3 ngày 22/12/2026: [đặc tả đầy đủ phần A và D–H](https://github.com/loveoverflowcom/vink/issues/1240#issuecomment-7949313193), [thư mục thiết kế](https://drive.google.com/drive/folders/1VzYzQQ16R02lt-J5jbqsGm-I6A8fchhh).
- Quyết định sản phẩm đã ký: [VDR-AUTH-GOOGLE-SIGN-IN@r2](../../decisions/proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r2.toml) và [VDR-AUTH-REGISTRATION-FLOW@r3](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml) (`PRODUCT_CONFIRMED`).
- **Triển khai (#1358):** ô đầu đã đổi thành Email (icon `Mail`, `autocomplete="username"`, `inputmode="email"`) và bước 3 thành “Tạo mật khẩu” chỉ có mật khẩu kèm ô email ẩn cho trình quản lý mật khẩu. Bộ ảnh thư mục 07 (`DESIGN_PROPOSED`) chờ duyệt digest. Xem kết quả từng kịch bản và phần còn phải thử tay tại [PR #1473](https://github.com/loveoverflowcom/vink/pull/1473).
- Đặc tả luồng và hợp đồng: [google-sign-in.md](google-sign-in.md) (mục 2, 6, 7), [password-authentication-design.md](password-authentication-design.md).
- Trang `/privacy`, `/terms` và khối Về Vink: [legal-pages-design.md](legal-pages-design.md) (#1238, đã có sau `VINK_LEGAL_DRAFT`).

| Chiều | Trạng thái |
| --- | --- |
| Giao diện | Đã duyệt (R3.3, 22/12/2026), gồm 10 trạng thái Google (và 10b) |
| Triển khai | Product Web, `/me` ([forms.rs](../../../apps/vink-web/src/account/forms.rs)). Nút Google chỉ hiện khi máy chủ báo khả dụng, mặc định tắt |
| Kiểm chứng trình duyệt | `verify web --scenario password` chạy cả pha Google với App, Identity và issuer giả ([google-sign-in-smoke.mjs](../../../apps/vink-web/e2e/google-sign-in-smoke.mjs)). Chưa đăng nhập Google thật, chưa kiểm bằng trình đọc màn hình |

Hai lựa chọn đã chốt theo R3.3:
- **#1238 CHOICE-01 = B.** Hai trang công khai `/privacy` và `/terms` trong Product Web (sau cờ `VINK_LEGAL_DRAFT`).
- **#1240 CHOICE-01 = A.** Google và mã email xếp dọc ở mọi bề rộng để giữ đủ nhãn "Tiếp tục với Google" và không đổi bố cục khi phóng chữ.

---

## A. Quy tắc chung và màu

- **Yên:** không viền nút, không đổ bóng, icon đứng trần không có nền (ngoại lệ duy nhất là nền trắng ngay sau chữ G theo hướng dẫn thương hiệu Google, xem mục D). Mỗi màn chỉ có một nút tím đặc.
- **Icon:** chỉ đặt ở ô nhập, phương thức đăng nhập phụ, hàng danh sách, tiêu đề mục. **Không** đặt icon ở nút chính (`Filled`), câu chuyển tài khoản và link pháp lý của màn đăng nhập, đăng ký.
- **Chữ:** Be Vietnam Pro cho giao diện. Sáng và tối dùng chung cấu trúc.

| Vai trò | Token | Sáng | Tối |
| --- | --- | --- | --- |
| Nền trang | `color.bg-page` | `#efe8f6` | `#17121d` |
| Thẻ | `color.surface-container-low` | `#f7f2fa` | `#211b29` |
| Chữ chính | `color.on-surface` | `#241d2d` | `#f0e7f8` |
| Chữ phụ, icon | `color.on-surface-variant` | `#5f566b` | `#d1c3db` |
| Nút chính | `--vk-action-primary-container` của `.vk-auth-entry` | `#6846a5` | `#70559a` |
| Chữ nút chính | `--vk-action-primary-content` của `.vk-auth-entry` | `#ffffff` | `#f0e3ff` |
| Nền nút phụ | `color.surface-container-high` | `#e8e0f0` | `#372e42` |
| Chữ nút phụ | `color.on-secondary-container` | `#31233d` | `#f2daff` |
| Link hành động | `color.primary` | `#6846a5` | `#d4bbff` |
| Gạch chân ô nhập | `color.outline`, khi focus `color.primary` | `#81768e` | `#a095ab` |
| Vạch "hoặc", bước chưa tới | `color.outline-variant` | `#d6cadd` | `#50455a` |
| Viền focus | `color.focus`, 3px, cách 2px | `#7250b4` | `#d4bbff` |

Nút phụ của `.vk-auth-entry` dùng `surface-container-high` ở cả nền sáng lẫn nền tối.

---

## D. Đăng nhập tại `/me`

```text
Screen #page-account — khách
  Region #auth-card — màn rộng là thẻ 440px, màn hẹp nằm thẳng trên nền trang
    Heading h1/h2     logo 44px (hẹp 40px) + "Đăng nhập" 28/600, cả cụm căn giữa
    [Status #auth-note]   chỉ khi quay về từ Google với gợi ý lỗi/hủy (xem phần F)
    Form #password-login
      Field           Email (icon Mail, inputmode="email", autocomplete="username")
      Field           Mật khẩu (icon LockOutline, có nút hiện/ẩn)
      [Button text]   Quên mật khẩu? (căn phải, chỉ khi khôi phục được bật)
      Button chính    Đăng nhập (không icon, chừa chỗ vòng chờ)    TẦNG 1
    Separator         "hoặc" (giữa hai đường 1px)
    Group #auth-alternatives, nhãn "Cách đăng nhập khác"          TẦNG 2
      Button phụ      Tiếp tục với Google (chỉ /me, chỉ khi google_available=true)
      Button phụ      Dùng mã email (icon Mail)
    Row               Chưa có tài khoản? Tạo tài khoản (không icon)  TẦNG 3
  Nav #auth-legal     Điều khoản sử dụng, Chính sách quyền riêng tư (không icon, khi mở bản nháp)  TẦNG 4
```

| Phần | Kích thước |
| --- | --- |
| Thẻ, màn rộng (≥ 760px) | 440px, đệm 32px, bo 28px, **neo gần mép trên** (cách mép trên 24px sau đệm trang) để bật/tắt Google và chuyển bước không làm xê dịch ô nhập hay nút Đăng nhập |
| Cột, màn hẹp (< 760px) | Tối đa 400px, lề hai bên 16px, nằm thẳng trên nền trang |
| Ô nhập | Nhãn 15/600 ở trên, vùng nhập 52px, gạch chân 1px (2px màu primary khi focus). Hai ô cách nhau 20px |
| Nút chính | Cao 48px, bo tròn hết, chữ 17/600, không icon, chừa sẵn chỗ vòng chờ để bề rộng và vị trí nhãn không đổi |
| Vạch "hoặc" | Chữ 12px giữa hai đường 1px (`outline-variant`). Cách nút chính 24px, cách nút phụ 20px |
| Nút phụ | Cao 44px, bo tròn hết, chữ 15/500, icon 20–24px, cả cụm icon và nhãn căn giữa. Hai nút cách nhau 8px, không có mũi tên |
| Chuyển tài khoản | Một dòng căn giữa, 15px, phần bấm 600 màu primary, vùng bấm cao 48px, không icon |
| Link pháp lý | 12px màu chữ phụ, tương phản ≥ 4,5:1, vùng bấm cao 48px, cách phần trên tối thiểu 20px. Màn hẹp neo xuống đáy, trên thanh dưới |

- **Khi Google chưa bật hoặc không đọc được trạng thái:** bỏ nút Google, giữ nguyên phần còn lại. Không để chỗ trống và không hiện nút mờ.
- **Reader** dùng chung form nhưng **không** hiện nút Google và **không** hiện `#auth-legal`, để người đọc không rời bài khi đang soạn nhận xét. **Staff** không có nút Google.
- **Nút "Tiếp tục với Google":** nhãn đúng `"Tiếp tục với Google"`. Dùng chữ G bốn màu chuẩn của Google (không đổi màu, không tải SDK/script). **Quyết định nền chữ G:** đối chiếu [hướng dẫn thương hiệu Sign in with Google](https://developers.google.com/identity/branding-guidelines), chữ G bốn màu chuẩn bắt buộc nằm trên nền trắng đặc khi đặt trên nút nền trung tính hoặc tối. Vì vậy chỉ phần nền tròn ngay sau chữ G mang màu `#ffffff`, giữ nguyên nền nút `surface-container-high`, không viền, không đổ bóng và giữ nguyên bố cục R3.3.

---

## E. Đăng ký 3 bước và màn bút danh

Dùng cùng thẻ, kích thước, màu và bốn tầng ở phần D. Mép trên của thẻ giữ cố định khi chuyển bước.

| Màn | Nội dung theo thứ tự | Nút chính (không icon) |
| --- | --- | --- |
| 1/3 Tạo tài khoản | Email · Nút chính · ("hoặc" + Tiếp tục với Google khi `/me` và `google_available=true`) · Dòng chuyển "Đã có tài khoản? Đăng nhập" | Gửi mã xác minh |
| 2/3 Xác minh email | Email kèm nút Đổi (`aria-label="Đổi email"`, icon bút) · Mã 6 chữ số (`OtpField`) · Giờ hết hạn kèm Gửi lại (…s) · Nút chính · Dòng chuyển "Đã có tài khoản? Đăng nhập" | Xác minh |
| 3/3 Tạo mật khẩu | Email kèm nút Đổi (`aria-label="Đổi email"`) · [ô email ẩn cho trình quản lý mật khẩu] · Mật khẩu (trợ giúp 10–128 ký tự) · [khối `#registration-reverify` khi phiên 30 phút hết hạn] · Nút chính · Dòng chuyển "Đã có tài khoản? Đăng nhập" | Tạo tài khoản |
| Bút danh (`needs_principal`) | Họ tên hoặc bút danh (`autocomplete="nickname"`) + trợ giúp · Nút chính · Không có vạch tiến độ | Tiếp tục |

- **Tiến độ:** ba vạch 40 × 6px dưới tiêu đề, cách nhau 6px (`outline-variant` cho bước chưa tới, `primary` cho bước hiện tại và đã qua), thay dòng chữ `Bước 1/3`. Tên đọc cho trình đọc màn hình là `"Bước 1 trên 3"`, `"Bước 2 trên 3"`, `"Bước 3 trên 3"`. Màn bút danh và `#google-confirm` không có vạch tiến độ.
- **Bản nháp ở bước 1.** Khi mở bản nháp (mặc định), `#auth-legal` mời đọc cả hai văn bản. Không hiển thị câu đồng ý trong form.
- **Nút Đổi và Gửi lại:** nền nhạt (`surface-container-high`), cao tối thiểu 44px vùng bấm (bề mặt 28px mở rộng hit area bằng `::before` 44px, hoặc cao trực tiếp 44px), chữ 14/600, có icon. Thiếu chỗ thì xuống dòng.
- **Ô mã (`OtpField`):** sáu vị trí gạch chân cao 56px, chữ 26/600, một `<input autocomplete="one-time-code" inputmode="numeric">` thật bên dưới.
- Người vào bằng Google bỏ qua bước 2 và 3 rồi tới màn bút danh, **không điền sẵn tên** từ Google.
- Mật khẩu mới dài 10–128 ký tự sau NFKC theo [O-12@r5](../../decisions/proposals/account/O-12.r5.toml) (`PRODUCT_CONFIRMED`).

---

## F. Mười trạng thái khi dùng Google

Giá trị `google=…` trên URL `/me` chỉ là gợi ý hiển thị; phiên thật luôn được đọc lại từ `GET /api/v1/auth/session` với `SessionOwner`. Không tin `google=ok` để chuyển trang hay coi là đã đăng nhập.

```text
Screen #page-account — quay về từ Google, chưa có phiên
  Region #auth-card
    Heading           Đăng nhập
    Status #auth-note icon 20px + một câu, ngay dưới tiêu đề
    …toàn bộ form ở phần D, không ẩn cách nào

Screen #google-confirm — google=confirm
  Region #auth-card
    Heading           Xác minh email (không có vạch tiến độ)
    Text              "Vink đã gửi mã 6 số tới email của tài khoản Google bạn vừa chọn. Nhập mã để tiếp tục."
    Form #google-confirm-form
      Field           Mã 6 chữ số (OtpField)
      Button chính    Xác minh
      Button chữ      Dùng cách khác (gọi DELETE /api/v1/auth/google)
  Nav #auth-legal     Điều khoản sử dụng, Chính sách quyền riêng tư (khi mở bản nháp)
```

| # | Trạng thái | Khi nào | Câu chữ | Màu icon |
| --- | --- | --- | --- | --- |
| 1 | Đang mở Google | Vừa bấm Google | Vòng chờ thay chữ G, nhãn giữ nguyên vị trí. Các cách khác chờ đến khi Vink nhận được địa chỉ Google, sau đó dùng được ngay. Nếu người dùng dừng điều hướng hoặc quay lại, nút Google hoạt động lại sau tối đa 8 giây | Primary |
| 2 | Nhập mã | `google=confirm` | Màn `#google-confirm` | Không có |
| 3 | Mã sai | `422 code_rejected` | Vạch chân đỏ, dưới ô: `"Mã chưa đúng. Hãy kiểm tra thư và nhập lại."` | Lỗi |
| 4 | Đã hủy | `google=cancelled` | `"Bạn đã hủy đăng nhập bằng Google."` | Phụ |
| 5 | Lượt hết hiệu lực | `google=closed`, `409 challenge_closed` | `"Lượt đăng nhập này không còn hiệu lực. Hãy bấm Tiếp tục với Google lần nữa."` | Phụ |
| 6 | Google chưa phản hồi | `google=unavailable`, `503` | `"Google chưa phản hồi. Hãy thử lại hoặc đăng nhập bằng cách khác."` | Lỗi |
| 7 | Email chưa xác minh | `google=unverified` | `"Google chưa xác minh email này. Hãy đăng ký bằng email."` | Phụ |
| 8 | Đã liên kết Google khác | `409 google_already_linked` (chỉ sau khi mã đúng) | `"Tài khoản Vink này đã liên kết với một tài khoản Google khác. Hãy đăng nhập bằng mật khẩu hoặc mã email."` | Lỗi |
| 9 | Thử quá nhiều lần | `google=limited`, `429` | Callback `google=limited` (không có số giây): `"Có quá nhiều yêu cầu. Hãy chờ ít phút rồi thử lại."` API `429` có `Retry-After`: `"Có quá nhiều yêu cầu. Hãy thử lại sau {N} giây."` (đếm ngược, hết giờ không tự gửi). API `429` không có `Retry-After`: câu không số như callback | Phụ |
| 10 | Tạm khóa | `google=suspended`, `403 principal_suspended` | `"Tài khoản đang bị tạm khóa trên Vink nên chưa thể đăng nhập."` | Lỗi |
| 10b | Khóa đăng nhập | `google=disabled`, `403 account_disabled` | `"Tài khoản đang bị khóa đăng nhập. Hãy liên hệ Vink để được hỗ trợ."` | Lỗi |

Khi `google=ok` và máy chủ xác nhận phiên: tới màn bút danh nếu `needs_principal`, hoặc về đích `next` hợp lệ (qua `safe_internal_next`) nếu `active`, không hiện thông báo.

### Ô thông báo `#auth-note`

- Bo 16px, đệm `14px 16px`, chữ 15px màu chữ chính, icon 20px, cách form 24px.
- Màn hẹp dùng `surface-container-low` trên nền trang; trong thẻ màn rộng dùng `bg-page`.
- Chỉ icon đổi sang `color.error` (`#ba1a1a`, tối `#ffb4ab`) với trạng thái lỗi; không dùng nền đỏ. Câu chữ tự đủ nghĩa.
- Nhận focus một lần (`tabindex="-1"`, `role="status"`) khi vừa quay về từ Google và trình đọc màn hình đọc một lần. Bấm chuyển sang một cách đăng nhập khác hoặc bắt đầu lượt Google mới sẽ xóa thông báo.
- Khi đếm ngược `Retry-After` (chỉ khi API trả header), phần chữ đếm giây đặt `aria-live="off"` để trình đọc màn hình không đọc từng giây; thông báo lỗi ban đầu đọc một lần bằng `role="alert"`.
- **Ghi chú kỹ thuật mở (`google=limited`):** callback redirect hiện không mang số giây. Web không bịa thời gian đếm ngược. Nếu chủ sản phẩm muốn hiển thị đếm ngược cả sau callback redirect, cần bổ sung trường vào hợp đồng App trước.

### Màn nhập mã `#google-confirm`

- Giống hệt nhau cho tạo mới (`google_sign_up`) và liên kết (`google_link`). Không hiện email và không gợi ý tài khoản đã tồn tại trước khi mã đúng.
- Không có nút Gửi lại và không hiện giờ hết hạn (hợp đồng Google hiện không trả hai trường này).
- Mã sai (`422 code_rejected`): giữ sáu số đã nhập để người dùng sửa, focus trở lại ô `#google-confirm-code`, gạch chân đỏ. Khi hết lượt (`409 challenge_closed`): xóa mã và quay về trạng thái 5 trên màn Đăng nhập.
- `"Dùng cách khác"` gửi `DELETE /api/v1/auth/google`. Chỉ khi nhận `204` mới xóa trạng thái và quay về màn Đăng nhập; nếu chưa xác nhận được hủy (`503`/mạng), giữ màn `#google-confirm`, hiện lỗi rõ và cho thử lại.
- Tải lại, quay lại hoặc mở hai tab không làm sống lại lượt đã đóng. Gợi ý `google` được gỡ khỏi URL khi hủy, đổi cách đăng nhập hoặc khi máy chủ xác nhận phiên. Web đọc gợi ý từ thanh địa chỉ hiện tại, không đọc từ router vì router giữ giá trị cũ.

---

## Thứ tự focus và thao tác bàn phím (đóng #1240 AC-03)

Thứ tự Tab trùng thứ tự DOM trên từng màn, viền focus `3px` màu `color.focus` cách `2px` (màu hệ thống `Highlight` ở `forced-colors: active`). Không tự động cướp focus khi hydrate hay refresh phiên nền; chỉ chuyển focus khi người dùng chủ động đổi mode, khi quay về từ Google với `#auth-note`, hoặc khi mã sai/lỗi validation trên ô hiện tại.

| Màn | Thứ tự Tab | Phím và hành vi |
| --- | --- | --- |
| Đăng nhập (`/me`) | (`#auth-note` khi mới quay về, `tabindex="-1"`, không nằm trong vòng Tab) → `#password-login-email` → `#password-login-password` → nút hiện/ẩn mật khẩu → `#forgot-password` (nếu bật) → `#password-login-submit` → `#google-sign-in` (nếu `/me` và khả dụng) → `#use-email-code` → `#use-registration` → `#auth-legal a` (nếu bật) | `Enter` gửi form ngoài IME composition (`!isComposing && keyCode !== 229`). `Space`/`Enter` kích hoạt nút hiện/ẩn mà không submit và giữ focus đúng chỗ. `Enter`/`Space` trên nút Google gọi `/api/v1/auth/google/start` và chỉ điều hướng tới `https://accounts.google.com/o/oauth2/v2/auth` |
| Đăng ký 1/3 | `#registration-address` → `#registration-send` → `#google-sign-in` (nếu `/me` và khả dụng) → `#use-password` → `#auth-legal a` | `Enter` gửi yêu cầu mã; chuyển sang Bước 2 focus `#registration-code` |
| Đăng ký 2/3 | `#registration-back` (Đổi) → `#registration-code` → `#registration-resend` → `#registration-verify-submit` → `#use-password` → `#auth-legal a` | Không autosubmit khi đủ 6 số. Dán có khoảng trắng tự gom lại, giữ số 0 đầu. Hết lượt khóa ô và focus `#registration-resend` |
| Đăng ký 3/3 | `#registration-back` (Đổi) → `#password-register-password` → nút hiện/ẩn → [các nút `#registration-reverify` nếu mở] → `#password-register-submit` → `#use-password` → `#auth-legal a` | Đổi email chỉ xóa form khi server xác nhận thu hồi phiên đăng ký. Xác minh lại xong focus `#password-register-submit`, không tự submit |
| Đăng nhập email 1/2 | `#sign-in-address` → `#sign-in-send` → `#use-password` → `#auth-legal a` | `Enter` gửi mã |
| Đăng nhập email 2/2 | `#sign-in-change` → `#sign-in-digits` → `#sign-in-resend` → `#sign-in-complete` → `#use-password` → `#auth-legal a` | Không autosubmit; dán có khoảng trắng tự gom, giữ số 0 đầu |
| Google xác nhận mã (`#google-confirm`) | `#google-confirm-code` → `#google-confirm-submit` → `#google-confirm-other` → `#auth-legal a` | Focus vào `#google-confirm-code` khi mở màn và sau `422 code_rejected`. `Enter` gửi mã ngoài IME composition. Không autosubmit. `Enter`/`Space` trên `Dùng cách khác` gọi `DELETE /api/v1/auth/google` |
| Bút danh (`#pen-name-form`) | `#pen-name` → `#pen-name-save` → `details.vk-auth-exit summary` → (`#sign-out` nếu mở) → `#auth-legal a` | `Enter` lưu bút danh ngoài IME composition. Xong chuyển về `next` hợp lệ nếu có |

---

## G. Điều phải giữ khi kiểm chứng

1. Mỗi màn có đúng một nút tím đặc (`--vk-ui-button--filled`).
2. Nút chính, vạch "hoặc", nút phụ, dòng chuyển và link pháp lý chung trục giữa với tiêu đề, sai số ≤ 1px.
3. Không cuộn ngang ở 320 CSS px, kể cả khi phóng chữ 200%.
4. Chữ đạt tương phản ≥ 4,5:1, gạch chân ô nhập và icon đạt ≥ 3:1, ở cả sáng và tối.
5. Vùng bấm cao tối thiểu 44px (48px cho link pháp lý và dòng chuyển).
6. Khi bật hoặc tắt Google, ô nhập và nút Đăng nhập không đổi vị trí.
7. Reader và Staff không có nút Google.
8. `/privacy` và `/terms` trả 200 khi không có cookie (mặc định mở bản nháp, trừ khi tắt tường minh).
