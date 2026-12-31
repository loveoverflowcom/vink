# Xác thực hai bước — đặc tả

Thành viên có thể bật bước hai bằng ứng dụng xác thực. Từ đó, mọi cách đăng nhập đều cần thêm một mã. Trang này giữ quy
tắc của [ACC-07](README.md#acc-07) (TOTP), [ACC-08](README.md#acc-08) (mã dự phòng) và [ACC-09](README.md#acc-09) (khôi phục
khi mất cả hai). **Identity có [RPC riêng](../../../services/vink-identity/contracts/rpc/v1/README.md), App có [API Product và Staff](../../../services/vink-app/contracts/http/v1/README.md), chưa mở cho người dùng.** Đăng nhập đang chạy vẫn theo [Auth Web](web-authentication.md),
[Google](google-sign-in.md) và [phiên Staff](staff-session.md).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | `PRODUCT_DIRECTION_CONFIRMED` cho T1–T20 và R1–R15, chủ sản phẩm chọn từng câu ngày 30/12/2026 ([#1452](https://github.com/loveoverflowcom/vink/issues/1452), [#1453](https://github.com/loveoverflowcom/vink/issues/1453)). Bảy bản quyết định ở [mục 9](#9-quyết-định-có-hiệu-lực) đều `PRODUCT_CONFIRMED` ngày 30/12/2026 |
| Kiến trúc | `DESIGN_PROPOSED`. [D-05@r1](authentication-authority.md) vẫn `PROVISIONAL` |
| Triển khai | Identity và API Product, Staff đã hỗ trợ TOTP và mã dự phòng. App mặc định tắt thiết lập. Đã có API khôi phục và lệnh vận hành, chưa có giao diện. Hàng “Xác thực hai bước” ở Quản lý tài khoản đang ghi “Sắp ra mắt” |
| Bằng chứng | Identity trên PostgreSQL: [bước hai](../../../services/vink-identity/tests/postgres/second_factor.rs), [khôi phục](../../../services/vink-identity/tests/postgres/factor_recovery.rs). [HTTP của App với Identity giả](../../../services/vink-app/src/http/identity_tests/two_factor.rs). [Hai binary thật](../../../xtask/src/identity/two_factor.py), chỉ chạy tay ([cách chạy](../../engineering/scoped-workflows.md#diễn-tập-phiên-bản-hai-bước)). [Hướng dẫn vận hành](authentication-operations.md). Mock của #1452 và #1453 chưa duyệt, màn khôi phục chưa có mock |

<!-- vdr: active VDR-AUTH-TOTP@r1 -->
<!-- vdr: active VDR-AUTH-RECOVERY-CODES@r1 -->
<!-- vdr: active VDR-AUTH-TWO-FACTOR-RECOVERY@r1 -->
<!-- vdr: active USER-08@r4 -->
<!-- vdr: active VDR-AUTH-GOOGLE-SIGN-IN@r3 -->
<!-- vdr: active VDR-STAFF-SECURITY@r2 -->
<!-- vdr: active VDR-ACCOUNT-DELETION@r2 -->

**Ngoài phạm vi:** passkey, SMS, thông báo đẩy, “Tin cậy thiết bị này” (T12), nhiều khóa TOTP trên một tài khoản, người liên hệ
tin cậy, ứng dụng di động. TOTP không chặn được trang giả mạo hỏi cả mật khẩu lẫn mã. Tài khoản bot dùng token, không có bước hai.

## 1. Thuật ngữ

| Tên trong sản phẩm | Nghĩa | Không nhầm với |
| --- | --- | --- |
| Bước một | Mật khẩu, mã email hoặc Google | Với tài khoản đã bật, bước một chưa cấp phiên |
| Mã ứng dụng (Vink Admin ghi “Mã xác thực”) | Mã 6 chữ số do ứng dụng xác thực sinh từ khóa TOTP | Mã email 6 chữ số, do Vink gửi |
| Khóa thiết lập | Khóa TOTP hiện một lần dưới dạng QR hoặc chữ | Mã dự phòng |
| Mã dự phòng | Mã dùng một lần, thay mã ứng dụng | Mã đặt lại mật khẩu |
| Khôi phục xác thực hai bước | Gỡ TOTP khi mất cả ứng dụng lẫn mã dự phòng | [Khôi phục mật khẩu](password-recovery.md), chỉ thay mật khẩu và không gỡ TOTP |

## 2. Việc nào cần gì

Áp dụng khi tài khoản **đã bật** TOTP. Mỗi dòng cần bước một, cộng **một** trong các mã có dấu ✓.

| Việc | Bước một | Mã ứng dụng | Mã dự phòng |
| --- | --- | :-: | :-: |
| Đăng nhập Product | Mật khẩu, mã email hoặc Google | ✓ | ✓ |
| Đổi ứng dụng, thêm mã đúng của khóa mới | Mật khẩu, hoặc mã email nếu không có mật khẩu | ✓ | ✓ |
| Tắt TOTP | Như trên | ✓ | ✓ |
| Tạo bộ mã dự phòng mới | Như trên | ✓ | ✓ |
| Xóa tài khoản | Mật khẩu hoặc mã email | ✓ | ✓ |
| Đổi email | Như luồng đổi email | ✓ | — |
| Đăng nhập Vink Admin | Mật khẩu | ✓ | ✓ |
| Xác thực lại ở Vink Admin, gồm thu hồi ghế cuối | Mật khẩu | ✓ | ✓ |

- **Bật lần đầu:** mật khẩu, hoặc mã email nếu tài khoản không có mật khẩu, rồi mã đúng đầu tiên của khóa mới.
- **Admin chưa bật:** bước hai vẫn là mã email. Admin đã bật thì Vink không gửi mã email nữa.
- **Cửa sổ 5 phút của Vink Admin** tính như nhau cho mã email, mã ứng dụng và mã dự phòng (T19, R9). Đánh đổi đã biết: người
  có cả mật khẩu và một mã dự phòng của Admin đổi được quyền ngay. Thư báo chỉ giúp phát hiện.
- **Mã email làm bước một ở quản lý, xóa tài khoản và đổi email** chỉ bị tiêu khi cả mã email lẫn bước hai cùng đúng.
  Nhập sai bước hai thì dùng lại được mã email đó tới khi hết hạn (chủ sản phẩm chọn ngày 31/12/2026). Giới hạn 10 lần
  sai trong 15 phút (T7) vẫn áp dụng. Khi đăng nhập, mã email đúng mở lượt chờ bước hai nên bị tiêu ngay.
- **Đổi email** chưa có trên Product. Quy tắc áp dụng cho RPC đang có ở Identity và cho giao diện sau này.
- **Xóa khi bị đình chỉ** nhận mã dự phòng, vì người bị đình chỉ không giữ phiên Product để vào trang quản lý.

## 3. Đăng nhập

1. Bước một đúng và tài khoản đã bật: Vink mở một lượt chờ, chưa cấp phiên, chưa ghi liên kết Google (T20).
2. Lượt chờ sống 5 phút và không quá hạn của giao dịch Google (T16).
3. Mã đúng: cấp phiên. Lúc này mới ghi liên kết Google nếu có.

| Tình huống | Kết quả |
| --- | --- |
| Sai 5 lần trong một lượt | Lượt đóng, đăng nhập lại từ đầu |
| Sai 10 lần trong 15 phút trên một tài khoản | Tạm chặn nhập mã. Hai loại mã tính chung (T7) |
| Dùng lại mã vừa dùng | “Mã này đã dùng”, chờ mã kế tiếp (T8). Áp dụng cả khi hai máy cùng hiện một mã |
| Hai yêu cầu cùng dùng một mã dự phòng | Một yêu cầu thành công |
| Mật khẩu đổi hoặc TOTP đổi giữa hai bước | Lượt chờ hết hiệu lực |
| Không kiểm được mã vì lỗi hệ thống | Không cấp phiên. Lỗi không bao giờ thành “bỏ qua bước hai” |

Người chưa qua bước một nhận cùng một câu trả lời dù tài khoản có bật TOTP hay không.

## 4. Một khóa, nhiều thiết bị

Mỗi tài khoản có một khóa TOTP và một bộ mã dự phòng (T10). Dùng khóa đó trên bao nhiêu thiết bị là tùy người dùng.

- Ứng dụng tự đồng bộ giữa các máy, hoặc người dùng quét cùng một QR bằng nhiều máy trong lúc thiết lập.
- Vink không biết số thiết bị nên không hiện tên hay số lượng. Màn quản lý chỉ ghi đã bật và ngày thêm.
- Bật xong thì không xem lại được QR hay khóa. Muốn thêm máy sau đó mà ứng dụng không đồng bộ thì đổi ứng dụng.
- Mất một máy thì đổi ứng dụng. Mọi máy dùng khóa cũ hết hiệu lực cùng lúc.

Chữ gợi ý ở màn thiết lập: “Bạn có thể quét mã này trên nhiều thiết bị.”

## 5. Bật, đổi và tắt

| Việc | Khóa TOTP | Bộ mã dự phòng | Phiên | Thư báo |
| --- | --- | --- | --- | --- |
| Bắt đầu thiết lập | Khóa chờ, sống 30 phút (T9). Chưa có hiệu lực | Chưa có | Không đổi | — |
| Bật | Có hiệu lực khi mã đầu tiên đúng (R2) | Cấp bộ mới, hiện một lần | Giữ phiên hiện tại, đăng xuất nơi khác | Có |
| Đổi ứng dụng | Khóa cũ dùng được tới khi mã của khóa mới đúng | Giữ nguyên (R6) | Giữ phiên hiện tại, đăng xuất nơi khác | Có |
| Tắt | Xóa | Hủy cả bộ (R6) | Giữ phiên hiện tại, đăng xuất nơi khác | Có |
| Đặt lại mật khẩu | Giữ nguyên (T13) | Giữ nguyên | Theo luồng đặt lại | Theo luồng đặt lại |
| Khôi phục | Xóa | Hủy cả bộ | Đăng xuất mọi nơi | Có |
| Xóa tài khoản | Xóa | Xóa | Đăng xuất mọi nơi | Theo luồng xóa |

TOTP là phương thức bước hai duy nhất. Khi có thêm phương thức khác, bộ mã dự phòng chỉ bị hủy lúc tắt phương thức cuối cùng.

## 6. Mã dự phòng

- 10 mã, mỗi mã 10 ký tự chia hai nhóm, ví dụ `7k2m9-xq4tr` (R1). Không phân biệt hoa thường, bỏ qua dấu gạch và khoảng trắng.
  Bộ ký tự bỏ những cặp dễ nhầm như `0` và `o`, `1` và `l`.
- Không xem lại được (R3). Quên lưu thì tạo bộ mới. Bộ cũ hết hiệu lực ngay (R5).
- Nhắc khi còn từ 3 mã trở xuống và khi hết (R7).
- Gửi thư khi một mã được dùng và khi tạo bộ mới (R8). Thư không chứa mã.

## 7. Khôi phục khi mất cả hai

**Thành viên** (đã chốt): gửi yêu cầu qua email đã xác minh, chờ 7 ngày rồi mới gỡ TOTP. Trong lúc chờ có thư báo và cho hủy.

**Người giữ ghế Admin** (đã chốt): không dùng đường email. Người vận hành xác minh ngoài hệ thống rồi chạy lệnh trên máy chủ. Lệnh
có nhật ký và gửi thư báo.

Chi tiết của đường email, chủ sản phẩm chọn cùng ngày ([#1470](https://github.com/loveoverflowcom/vink/issues/1470)):

| ID | Lựa chọn |
| --- | --- |
| R11 | Hết 7 ngày, TOTP không tự gỡ. Người dùng quay lại trong 7 ngày tiếp theo, qua bước một và nhập mã email mới |
| R12 | Hủy bằng liên kết trong thư không cần đăng nhập, bằng phiên đang có, hoặc tự hủy khi qua được bước hai |
| R13 | Gửi thư lúc yêu cầu, trước mốc 7 ngày một ngày, lúc hủy và lúc gỡ xong |
| R14 | Đặt lại mật khẩu không hủy và không rút ngắn. Đổi email, đổi ứng dụng, tắt TOTP hoặc xóa tài khoản thì hủy |
| R15 | Người bị đình chỉ được khôi phục, quyền đã bị đình chỉ không mở lại. Tài khoản bị vô hiệu hóa ở Identity thì không |

Gỡ xong thì mọi thiết bị bị đăng xuất, bộ mã dự phòng bị hủy và người dùng đăng nhập lại. Được cấp ghế Admin trong lúc chờ thì yêu
cầu bị đóng.

App đọc ghế Admin hiện hành khi mở yêu cầu và khi hoàn tất. Identity không gọi App và không biết ai là Admin. Đánh đổi đã biết: ai
giữ được hộp thư đủ 7 ngày mà chủ tài khoản không để ý vẫn gỡ được TOTP.

[Quy trình vận hành](authentication-operations.md#khôi-phục-xác-thực-hai-bước) và
[ca kiểm PostgreSQL](../../../services/vink-identity/tests/postgres/factor_recovery.rs) dùng giờ của cơ sở dữ liệu.
Mốc gửi thư nhắc là 144 giờ. Cửa sổ hoàn tất bắt đầu từ giờ thứ 168 và đóng đúng giờ thứ 336.
Phải bắt đầu cả bước một lẫn lượt nhận mã email mới trong cửa sổ này. Liên kết trong thư chỉ dẫn
đến trang xác nhận dự kiến. Muốn hủy cần gửi POST sau khi xác nhận.

## 8. Dữ liệu và thiết kế đề xuất

- **Owner.** Khóa, mã dự phòng, lượt chờ, yêu cầu khôi phục và thư báo thuộc cơ sở dữ liệu Identity. App giữ HTTP, cookie, ghế Admin
  và cờ mở tính năng.
- **Tham số TOTP.** RFC 6238 với SHA-1, 6 chữ số, 30 giây, chấp nhận lệch một chu kỳ mỗi phía, để chạy với ứng dụng phổ biến.
- **Khóa TOTP** được mã hóa, khóa giải mã nằm ngoài cơ sở dữ liệu. **Mã dự phòng** chỉ lưu dạng băm.
- **Không ghi** khóa, mã, handle hay khóa hủy vào nhật ký, đường dẫn, query string, thư báo hoặc bộ nhớ của trình duyệt.
- **Xóa tài khoản** xóa khóa, bộ mã, lượt chờ và yêu cầu khôi phục cùng thông tin đăng nhập.
- **Bản cũ.** Identity bản trước không được cấp phiên cho tài khoản đã bật. App phải lên trước Identity.
- **Mở tính năng.** Mặc định tắt. Khi mở thì mở cho mọi thành viên cùng lúc (T4), sau khi mục 7 có đủ mã, giao diện và diễn tập.
  Tắt lại chỉ chặn thiết lập mới, không bỏ bước hai của người đã bật (chủ sản phẩm chọn ngày 30/12/2026).

Ở Identity, mã ứng dụng chỉ được chấp nhận nếu chu kỳ lớn hơn mọi chu kỳ đã dùng của khóa đó. Identity khóa dòng tài khoản
trước khi kiểm, tính hạn theo đồng hồ PostgreSQL sau khi chờ và dành lượt thử chung cho hai loại mã. Giao dịch thành công
ghi lần dùng, liên kết Google nếu có, phiên qua cửa cấp phiên duy nhất và thư báo nếu cần. Một giao dịch bị hủy sẽ hoàn tác
tất cả các thay đổi này. Với mã sai, giao dịch chỉ ghi nhận lần thử và trạng thái của lượt chờ.

Khóa dùng AES-256-GCM, dữ liệu xác thực gồm tài khoản, thế hệ, phiên bản khóa và trạng thái thiết lập. Mỗi mã dự phòng được
băm bằng Argon2id với salt riêng và định danh tài khoản (CHOICE-01 A). Dò hết mười mã tốn tối đa mười lần kiểm trong nhóm
tác vụ băm mật khẩu có giới hạn. Thư báo dùng hàng đợi `security_notices` riêng (CHOICE-02 A) để giữ ràng buộc sáu chữ số
và khả năng đọc của worker cũ trên `mail_deliveries`.

| Lát | Phạm vi |
| --- | --- |
| [#1466](https://github.com/loveoverflowcom/vink/issues/1466) | Identity gom một cửa cấp phiên, giữ nguyên hành vi |
| [#1467](https://github.com/loveoverflowcom/vink/issues/1467) | Identity: lưu trữ, vòng đời, RPC |
| [#1468](https://github.com/loveoverflowcom/vink/issues/1468) | App: API Product và Staff, Identity giả, kiểm hai binary |
| [#1470](https://github.com/loveoverflowcom/vink/issues/1470) | Khôi phục khi mất cả hai |
| Chưa tách | Giao diện Vink Web và Vink Admin, sau khi duyệt mock |

## 9. Quyết định có hiệu lực

Chủ sản phẩm ký cả bảy bản ngày 30/12/2026. Tra SHA-256 và lời ký bằng `cargo xtask decision query <ID>`. Chữ ký không mở tính
năng và không đổi mức triển khai.

| Bản đã ký | Nội dung | Thay cho |
| --- | --- | --- |
| [VDR-AUTH-TOTP@r1](../../decisions/proposals/account/VDR-AUTH-TOTP.r1.toml) | T1, T2, T4–T17, T20 | ID mới |
| [VDR-AUTH-RECOVERY-CODES@r1](../../decisions/proposals/account/VDR-AUTH-RECOVERY-CODES.r1.toml) | R1–R8, T18 | ID mới |
| [VDR-AUTH-TWO-FACTOR-RECOVERY@r1](../../decisions/proposals/account/VDR-AUTH-TWO-FACTOR-RECOVERY.r1.toml) | R10–R15. Phần B của r1 ghi R11–R15 là đề xuất vì được soạn trước khi có câu trả lời; nội dung trùng với lựa chọn | ID mới |
| [USER-08@r4](../../decisions/proposals/account/USER-08.r4.toml) | Bước hai của Vink Admin không chỉ là mã email | `USER-08@r3` |
| [VDR-AUTH-GOOGLE-SIGN-IN@r3](../../decisions/proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r3.toml) | Google chỉ là bước một, liên kết sau bước hai | `VDR-AUTH-GOOGLE-SIGN-IN@r2` |
| [VDR-STAFF-SECURITY@r2](../../decisions/proposals/account/VDR-STAFF-SECURITY.r2.toml) | T3, T19, R9 | r1, chưa từng được ký |
| [VDR-ACCOUNT-DELETION@r2](../../decisions/proposals/account/VDR-ACCOUNT-DELETION.r2.toml) | T14 và T18 khi xóa tài khoản | r1, chưa từng được ký |

T21 không còn áp dụng, vì T19 đã cho mã dự phòng mở cửa sổ 5 phút.
