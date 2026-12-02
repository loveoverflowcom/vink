# Phiên Product và Staff (#744)

Phiên Staff đã có tại Identity và App, cấu hình mặc định đóng. [Router nghiệp vụ #745](../moderation/staff-router.md)
dùng hợp đồng này. [#747](https://github.com/loveoverflowcom/vink/issues/747) đã chốt tên Vink Admin,
phiên và các gate sản phẩm. [#746 / PR #782](https://github.com/loveoverflowcom/vink/pull/782)
đã tích hợp consumer Staff kiểm thử tách build. Ứng dụng Vink Admin và kiểm chứng gate production
thuộc các lát triển khai sau.

| Quyết định hiện hành | Trạng thái |
| --- | --- |
| D-05@r1 — Identity là authority, phiên opaque | `PROVISIONAL` ([ADR](authentication-authority.md)) |
| ADM-01@r1 — ghế admin do operator cấp | `PRODUCT_CONFIRMED` ([kiểm duyệt](../moderation/implementation.md)) |
| #747 Q01–Q05, Q13 | `PRODUCT_CONFIRMED` — Vink Admin riêng, Moderator trên Product với preset Works + Comments qua grants/groups |
| #747 Q14 | `PRODUCT_CONFIRMED` — Cloudflare Access, Staff TTL ngắn hơn, MFA và xác thực lại thao tác nhạy cảm. Gate runtime còn mở |
| O-11@r1 / O-11@r3 (phiên sau reset mật khẩu) | `OPEN` / `PENDING` — không đổi ở đây |

## 1. Ai xác thực, ai quyết định

Identity cấp và xác minh **purpose** bất biến của từng phiên (`product` hoặc `staff`). Purpose
chỉ là sự thật xác thực, không mang vai trò hay quyền. App đọc binding, standing (đình chỉ,
xóa tài khoản) và ghế admin **ở mỗi request**, không cache, không đọc vai trò từ token.
Projection trả về trình duyệt chỉ để hiển thị.

Một tài khoản có thể giữ cùng lúc một phiên Product và một phiên Staff. Hai phiên đăng xuất,
hết hạn và bị thu hồi riêng. Đăng xuất hoặc thay thế phiên chỉ thu hồi credential có đúng
purpose của bề mặt. Thu hồi theo tài khoản (vô hiệu hóa, reset mật khẩu, đổi email)
đóng cả hai.

## 2. Phương án đã chọn (CHOICE-01 = A, có gia cố)

Thêm cột `sessions.purpose` bất biến (mặc định `product`) vào bảng phiên hiện có thay vì bảng
riêng (B). Ba lớp bảo đảm verifier cũ không bao giờ nhận phiên Staff:

1. **Tiền tố riêng.** Product `vink_s1_…`, Staff `vink_t1_…`. Verifier mới từ chối sai tiền tố
   trước khi đọc DB (`wrong_purpose`).
2. **Miền băm riêng.** Staff băm với `vink-identity/staff-session/v1\0`, Product giữ
   `vink-identity/session/v1\0`. Verifier trước #744 không thể khớp một dòng Staff, kể cả khi
   đổi tiền tố hay sau khi khôi phục dữ liệu.
3. **Trigger bất biến** chặn đổi purpose sau khi cấp.

B (bảng riêng) cần hai đường revoke/expiry/prune và hai bộ test cho cùng hành vi; A tận dụng
một transaction thu hồi theo tài khoản và một prune. Phiên cũ trước migration nhận `product`
từ DEFAULT, đúng hợp đồng "chỉ phiên cũ từ migration tin cậy tiếp tục như Product".

## 3. Hợp đồng

### Identity RPC v1 (thêm field)

- `verify-credential`, `sign-in/complete`, `password/sign-in` và `sessions/revoke` nhận `purpose`
  tùy chọn. Vắng là `product`; giá trị lạ là `400 malformed_request`. Phiên trả về có
  `session.purpose`. Thu hồi với credential của purpose khác trả `revoked: false`.
- `rejected.reason`: thêm `wrong_purpose` (verify) và `no_account` (Staff không bao giờ tạo tài
  khoản qua mã email).
- `email/verified`, đổi email, đăng ký chỉ dành cho phiên Product.
- Operator: `vink-identity sessions revoke staff` thu hồi mọi phiên Staff đang mở
  (`revoked_reason = purpose_retired`), không đụng Product.
- Chi tiết và fixture: [README RPC](../../../services/vink-identity/contracts/rpc/v1/README.md).

### App

- Product gửi đúng wire cũ (không có `purpose`), nên Product không đổi request hay số round-trip.
- Staff gửi `"purpose":"staff"` và **bắt buộc** nhận lại `staff`. Identity cũ trả `400` cho field
  mới hoặc không echo: App coi là lỗi phụ thuộc `503`, thu hồi phiên vừa cấp và không giao cookie.
- Cửa Staff chỉ có khi đặt `VINK_STAFF_ORIGIN` (host khác `VINK_PUBLIC_ORIGIN`, cần Identity,
  cấm cùng `VINK_DEV_PRINCIPAL`). Route tạo phiên mới còn cần `VINK_STAFF_SIGN_IN`
  (mặc định `enabled` ở local, `disabled` ở production).
- Route: `POST /api/v1/staff/auth/login`, `POST /api/v1/staff/auth/sign-in/challenges`,
  `POST /api/v1/staff/auth/sign-in/complete`, `GET|DELETE /api/v1/staff/auth/session`
  ([hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/README.md#staff-entrance-744)).
- Cookie `__Host-vink_staff_session`: `Secure`, `HttpOnly`, `Path=/`, không `Domain`,
  `SameSite=Strict` (đăng nhập là request cùng origin bằng `fetch`; không có điều hướng
  cross-site nào cần mang cookie). Challenge: `__Host-vink_staff_sign_in`, cũng `Strict`.
- Request có `Origin` phải mang đúng một giá trị origin Staff, kể cả GET. Method không an toàn bắt buộc có.
  Bề mặt Product từ chối origin Staff và ngược lại.
- Cửa Staff chỉ nhận **đúng một** cookie Staff. Có `Authorization` (kể cả kèm cookie), hai cookie
  Staff hoặc giá trị sai định dạng: `422 validation_failed` (`field: session`), không thử phương
  thức khác. Cookie Product không phải credential Staff (`anonymous`).
- Đăng nhập Staff dùng lại mật khẩu hoặc mã email (#703), không đăng ký, không tạo principal,
  không đổi từ phiên Product (có `Authorization` là `422`). Tài khoản không phải admin đang hoạt
  động: phiên vừa cấp bị thu hồi trước khi trả `403 staff_ineligible`.
- `StaffAdmin` (extractor) là phép kiểm cửa vào cho route quản trị của #745: phiên Staff hợp lệ,
  principal bound, không đình chỉ/xóa, đang giữ ghế admin **tại thời điểm request**.

Thứ tự ở mỗi request Staff: carrier → Identity `verify(staff)` → binding/standing → ghế admin
(`admin_seat_now`, đọc dòng của actor). Identity từ chối là `anonymous`; App từ chối là
`ineligible`/`403`; Identity, directory hoặc DB không trả lời là `503`.

## 4. Ma trận chấp nhận

| Bề mặt | Purpose | Vai trò hiện hành | Capability | Target | Kết quả |
| --- | --- | --- | --- | --- | --- |
| Product (`/api/v1/*`) | product | khách | đọc công khai | tác phẩm công khai | cho phép |
| Product | product | principal active | theo route (owner, grant theo target) | theo route | App quyết như trước #744 |
| Product | staff | bất kỳ | — | — | `401` (Identity: `wrong_purpose`) |
| Staff (`/api/v1/staff/*`) | staff | admin active, có ghế | vào cửa Staff | nền tảng | cho phép, projection tối thiểu |
| Staff | staff | Moderator chỉ có grant Works/Comments | — | — | `ineligible` / `403` |
| Staff | staff | đình chỉ, đã xóa, chưa bound, mất ghế | — | — | `ineligible` / `403` |
| Staff | product (cookie hoặc Bearer) | bất kỳ | — | — | `anonymous` / `422` |
| Product | product | Moderator, kể cả người đồng thời giữ ghế Admin | Works/Comments theo preset hoặc grant sẵn có | đúng phạm vi và target | capability hiện hành, không kế thừa ghế Staff |

Q02/Q05 chọn Product Session hiện có cho Moderator; cửa Staff dành cho Admin. Ma trận đầy đủ ở
[đặc tả V1](../moderation/community-moderation-v1.md#quyền-theo-phiên-và-đối-tượng).

Phép kiểm lặp lại khi ghi bền vững: mỗi lệnh admin của #745 vẫn gọi `require_admin` trong
transaction ghi của chính nó (khóa ghế theo [moderation](../moderation/implementation.md)).
`StaffAdmin` không thay phép kiểm đó. Không dùng TTL cache, vai trò trong token hay projection
cũ để cho phép.

## 5. Nâng cấp, dừng phát hành, rollback

**Nâng cấp** (mọi bước giữ Product chạy):

1. Sao lưu Identity theo [owner PostgreSQL](../../../services/postgres/README.md).
2. Chạy `vink-identity migrate` (migration `20261210000000_session_purpose`). Phiên cũ thành
   `product`. Identity cũ đang chạy vẫn phục vụ Product (INSERT Product không ghi cột purpose).
3. Thay **mọi** process Identity bằng bản mới. Kiểm readiness.
4. Thay App. Product vẫn gửi wire cũ, nên App mới chạy được với Identity cũ và ngược lại.
5. Chỉ khi mọi verifier còn nhận traffic đều là bản mới: đặt `VINK_STAFF_ORIGIN`, rồi (sau khi kiểm chứng gate Q14)
   `VINK_STAFF_SIGN_IN=enabled`.

**Ma trận phiên bản**

| App | Identity | Product | Staff |
| --- | --- | --- | --- |
| cũ | cũ | như trước | không có |
| cũ | mới (đã migrate) | như trước (không gửi purpose = product) | không có route |
| mới | cũ | như trước (wire cũ) | đóng: `400`/không echo → `503`, phiên đã cấp bị thu hồi |
| mới | mới | như trước | mở theo cấu hình |

**Dừng phát hành Staff** (không cần rollback binary): đặt `VINK_STAFF_SIGN_IN=disabled` hoặc bỏ cả
hai biến Staff. Khởi động lại mọi App và để các request đăng nhập đang chạy kết thúc trước khi
chạy `vink-identity sessions revoke staff`. Phiên Product tiếp tục hoạt động.

**Rollback binary sau khi đã phát Staff**: dừng phát hành như trên trước, sao lưu, rồi chạy
[down migration](../../../services/vink-identity/migrations-rollback/20261210000000_session_purpose.down.sql)
(xóa dòng Staff, gỡ cột) cùng lúc đưa Identity/App cũ trở lại. Binary cũ gặp migration lạ sẽ báo
schema `Diverged`, nên phải chạy down migration trước. Verifier cũ không khớp được credential
Staff kể cả nếu một bản sao lưu còn chứa dòng Staff (miền băm riêng).

## 6. Reset mật khẩu, khôi phục PostgreSQL, tranh chấp

- **Reset/đổi email/vô hiệu hóa** thu hồi mọi phiên của tài khoản, cả Product và Staff, trong cùng
  transaction (theo hành vi hiện hành; O-11@r1 `OPEN`, r3 `PENDING` không đổi ở đây).
- **Khôi phục Identity từ bản sao lưu** có thể làm sống lại phiên đã thu hồi sau thời điểm sao lưu.
  Trước khi nhận lại traffic đặc quyền: đóng cửa Staff, chạy `vink-identity sessions revoke staff`,
  rồi mở lại; admin đăng nhập lại. Với Product, áp dụng runbook khôi phục hiện có.
- **Khôi phục App** có thể làm sống lại ghế admin đã gỡ: đối chiếu `vink-app admin list` với audit
  ghế trước khi mở cửa Staff. Vì App kiểm ghế ở mỗi request, ghế đúng là đủ.
- **Tranh chấp**: đăng nhập Staff chờ khóa tài khoản khi vô hiệu hóa đang chạy, rồi thấy tài khoản
  đã tắt và không cấp phiên. Gỡ ghế trong lúc request đang chạy: request cửa vào có thể đã đọc
  ghế cũ, nhưng mọi lệnh admin kiểm lại tại commit theo thứ tự khóa của owner kiểm duyệt.

## 7. Gate trước production (Q14)

Q01/Q13/Q14 chốt Vink Admin tại `https://admin.vink.forum` (app đích `apps/vink-admin`).
Bốn nhóm chức năng là Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống (gồm Nhật ký).
Cloudflare Access bảo vệ cửa vào; App vẫn xác minh riêng Staff Session và ghế. Phiên Staff
có TTL ngắn hơn Product, yêu cầu MFA và xác thực lại thao tác nhạy cảm.

Cho phép thu hồi ghế Admin cuối qua UI sau khi cảnh báo rõ mất quyền quản trị, người dùng xác
nhận hậu quả và xác thực lại. Commit ghi audit và lần gọi sau kiểm lại ghế. Hệ thống không tự cấp
lại ghế. Đề xuất cho lát vận hành: diễn tập bootstrap/recovery bằng `vink-app admin add|remove|list`
với quyền operator độc lập khỏi UI, cookie và Cloudflare Access; kiểm cả trường hợp không còn ghế.

Nền #744 cấp hai purpose độc lập nhưng hiện Staff vẫn dùng TTL tuyệt đối 30 ngày của Identity.
Trước production cần cấu hình và kiểm chứng origin, TTL cụ thể, MFA, reauth (gồm ghế cuối),
Cloudflare Access và đường phục hồi. Tại baseline không có `VINK_STAFF_ORIGIN` thì không mount
Staff; production mặc định không cho đăng nhập Staff. Moderator dùng xác nhận, lý do theo
policy, rate limit và audit trên Product.

## 8. Hợp đồng router nghiệp vụ (#745)

- Dùng `StaffAdmin` cho route quản trị nền tảng; giữ `require_admin` tại commit của từng lệnh.
- Không dùng phiên Product cho route Staff, không thêm fallback sang Bearer.
- Business client Staff và DTO hồ sơ/avatar Product (#748) ở ngoài `vink-web-auth` (#733);
  #744 không đổi package Web nào.

## 9. Bằng chứng

| Kiểm | Nơi |
| --- | --- |
| Tiền tố, miền băm, wire và fixture | `services/vink-identity/src/{email_code,http}.rs`, `services/vink-app/src/identity/` |
| Hai phiên một tài khoản, không tạo tài khoản, thu hồi theo tài khoản, khóa khi vô hiệu hóa, migration/rollback | `services/vink-identity/tests/postgres/session_purpose.rs` |
| Carrier, origin, outage, echo, ca từ chối qua Identity giả trên Unix socket | `services/vink-app/src/http/mod.rs` (`identity_tests`) |
| Ghế, grant, đình chỉ, xóa tài khoản, extractor `StaffAdmin` trên PostgreSQL | `services/vink-app/tests/postgres/staff_session.rs` |
| Hai binary thật: đóng mặc định, khóa production, hai phiên, dùng chéo, đăng xuất riêng, ghế, Moderator, đình chỉ, outage, revoke staff, vô hiệu hóa | `xtask/src/identity/email_code/staff_session.rs` (`cargo xtask verify postgres lifecycle`) |

Kết quả từng lần chạy (SHA, lệnh, gate còn `NOT_RUN`) ghi ở PR và issue #744, không ở đây.
