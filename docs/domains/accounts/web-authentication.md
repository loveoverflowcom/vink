# Auth Web: mật khẩu, mã email và trạng thái phiên

Trạng thái: **đã triển khai cho Web, kiểm chứng trong môi trường thử** (App + Identity thật, outbox
cục bộ, Chrome headless trên loopback). D-05 vẫn **Provisional**; tài liệu này không mở đăng nhập
production — các điều kiện còn mở nằm ở [ADR §9](authentication-authority.md) và
[runbook §3](authentication-operations.md).

Phạm vi `AUTH-PASSWORD-WEB-01`: mật khẩu là lựa chọn đầu trên `/me`; khách có thể tạo
tài khoản hoặc dùng mã email. Cả hai đi qua bút danh nếu máy chủ trả `needs_principal`.
Tài khoản dùng mã email giữ nguyên bút danh, principal và bản nháp. Dùng [API Auth đã có](../../../services/vink-app/contracts/http/v1/README.md#sign-in-d-05).
[Bố cục và tương tác](password-authentication-design.md) kế thừa trang Tôi.

Từ 26/12/2026, [USER-08@r3](../../decisions/proposals/account/USER-08.r3.toml), [O-12@r5](../../decisions/proposals/account/O-12.r5.toml)
và [VDR-AUTH-REGISTRATION-FLOW@r3](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml)
đã `PRODUCT_CONFIRMED`: đăng nhập bằng email + mật khẩu, bước 3 chỉ đặt mật khẩu 10–128 ký tự. [Ngoại lệ Google](google-sign-in.md)
giữ nguyên, đã có code và mặc định tắt. Web [#1358](https://github.com/loveoverflowcom/vink/issues/1358) chỉ gửi
`username` khi người dùng nhập tên cũ trong thời gian chuyển. Ở bước 3, người dùng chỉ nhập mật khẩu. Web gửi kèm
email đang hiển thị để [App và Identity](../../../services/vink-app/contracts/http/v1/README.md#sign-in-d-05)
đối chiếu với cookie dùng chung giữa các tab.

[USER-08@r4](../../decisions/proposals/account/USER-08.r4.toml) và
[VDR-AUTH-GOOGLE-SIGN-IN@r3](../../decisions/proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r3.toml)
giữ quy tắc email trên và bổ sung [bước hai](two-factor-authentication.md) cho tài khoản đã bật TOTP.
Đây là đích đã duyệt ngày 30/12/2026, nằm ngoài phần triển khai của #1358. Bảng dưới giữ trạng thái lịch sử.

Đối soát tại base `7d9dc54f63a2b759cc5979007dd4f665fe0ec86f`; snapshot registry SHA-256
`70a6a63ebbf19622599853050ca0910a3dbd99fdca9b4ceab4f87bfede908107`:

| Yêu cầu/quyết định tại base trên | Trạng thái và nguồn |
| --- | --- |
| ACC-03 / USER-08@r2 | Must — Pilot / `PRODUCT_CONFIRMED`: [PRD §14.6](../../product/requirements.md#146-tài-khoản-acc-03), [DecisionDelta](../../product/product-decision-history.md) tại `af3c34b` dòng 41 |
| O-12@r2 / O-12@r3 | `O-12@r2` đang hiệu lực (`PRODUCT_CONFIRMED`: [proposal](../../decisions/proposals/account/O-12.r2.toml), [signoff](../../decisions/signoffs/account/O-12.r2.toml), 10–128 code point). Đề xuất [O-12@r3](../../decisions/proposals/account/O-12.r3.toml) (`PENDING`, chưa có signoff) nâng mức tối thiểu mật khẩu mới lên 15–128 code point sau NFKC và từ chối mật khẩu phổ biến/rò rỉ theo NIST SP 800-63B-4; login giữ đường tương thích cho tài khoản 10–128 ký tự và hash cũ |
| VDR-AUTH-REGISTRATION-FLOW@r1 | `PENDING` ([proposal](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r1.toml), chưa có signoff): đăng ký 3 bước trên cùng URL + màn bút danh riêng (`needs_principal`), phiên đăng ký cố định 30 phút (`__Host-vink_reg_session`), xác minh lại tại chỗ ở Bước 3, và thống nhất email OTP chưa có tài khoản sang Bước 3 |
| O-11@r1 | `OPEN` ở registry; 13/11 chủ sản phẩm xác nhận kênh email và luồng riêng ở [#181](https://github.com/loveoverflowcom/vink/issues/181). [Proposal r2](../../decisions/proposals/account/O-11.r2.toml) pending, chưa có runtime |
| D-05@r1 | `PROVISIONAL`: [decision log](../../architecture/decision-log.md) tại `73ab92f` dòng 47 và [ADR](authentication-authority.md). Gate production giữ nguyên |

## 1. Một nguồn trạng thái phiên

| Phần | Nơi | Vai trò |
|---|---|---|
| Cơ chế phiên headless: `SessionOwner<P>` (ticket, generation, `AppScope`), `AuthLane`, phân loại `AuthError`; feature `browser`: client `/api/v1/auth/*`, đọc phiên có giới hạn, `TabChannel`, hook phản hồi lỗi quyền | [`vink-web-auth`](../../../packages/web-auth/README.md) | Rust thuần, không Leptos/UI/copy/service crate (#733); `verify static repo` chặn cả cạnh optional và bắc cầu |
| `CurrentAccount` là projection, `SessionOwner` của Product (fence profile/appearance/notification), `text_survives`, copy lỗi (`AuthCopy`) | [`session.rs`](../../../apps/vink-web/src/session.rs) | Policy và chữ của Product; truyền tường minh `app_scope = vink-product`, kênh `vink-session` |
| `Session` (`standing`, `principal`, `scope`) và vùng Tài khoản | [`account.rs`](../../../apps/vink-web/src/account.rs) | Bridge reactive mỏng do shell cấp một lần cho mỗi tab; điều phối I/O và chiếu signal từ cùng owner |
| Workflow tài khoản (đăng ký, mã, khôi phục, bút danh, xóa) | [`api.rs`](../../../apps/vink-web/src/api.rs), [`account/`](../../../apps/vink-web/src/account.rs) | Route/DTO riêng của Product, đi qua client và lane của package |

Quy tắc:

- **Chỉ server quyết định.** Trạng thái (`Unknown`, `Anonymous`, `NeedsPrincipal`, `Suspended`,
  `Active`, `Unavailable`) chỉ đổi theo câu trả lời của lần hỏi mới nhất; lần hỏi cũ trả lời muộn bị
  bỏ, nên một “anonymous” chậm không gỡ được lần đăng nhập vừa xong.
- **Generation.** `scope` vẫn có dạng principal/generation và chỉ tồn tại ở `Active`. Generation
  tăng khi principal đổi, hoặc khi đọc lại thành công sau một tín hiệu đổi phiên dù principal
  vẫn là người cũ. Bàn viết, Publication, thảo luận và ghi nhận dùng cùng scope; phản hồi của
  thao tác riêng tư trước đó bị bỏ theo cơ chế của từng view.
- **Vòng đời form và lượt ghi.** [AuthGate](../../../apps/vink-web/src/account/flow.rs) của Product
  bọc `AuthLane` của package và giữ một lượt ghi trong tab cho đăng nhập, đăng ký, mã email,
  khôi phục, bút danh, xóa tài khoản và đăng xuất; Product chỉ thêm copy, gợi ý gửi lại và
  danh sách thao tác có thể đổi phiên. Request nghiệp vụ không đi qua lane này.
  Form đang gắn mới được nhận kết quả. Tín hiệu đổi phiên vô hiệu form kể cả `needs_principal`
  → `needs_principal`; đóng form không nhả lượt ghi. Bỏ kết quả UI không ngăn Set-Cookie, nên
  [adapter phiên](../../../apps/vink-web/src/account/browser.rs) đọc lại cookie thực tế khi một lượt
  có thể đã đổi phiên. Không bảo đảm thứ tự các thao tác độc lập giữa hai tab.
- **Lỗi tạm thời giữ trạng thái đã xác nhận.** Server tự xét quyền từng request; một lần `503` hay
  mất mạng không đăng xuất trang và không bỏ chữ đang viết.
- **Dữ liệu form.** Password và mã chỉ ở input và request đang xử lý; input đọc giá trị DOM lúc
  submit để hỗ trợ autofill. Không đưa chúng vào storage, URL, log, SSR hoặc tin nhắn giữa tab.
  SSR chưa biết phiên; trang hỏi sau hydration. Dữ liệu đã gửi không thể hủy bằng cách đóng form.
- **Khi nào hỏi lại:** sau hydration, khi cửa sổ lấy lại focus, khi một request riêng tư trả `401`,
  sau mỗi thao tác đăng nhập/đăng xuất/tạo bút danh, và khi tab khác báo có thay đổi. Tab khác chỉ
  nhận một tín hiệu `BroadcastChannel` **không mang dữ liệu** rồi tự hỏi server.
- **Một lượt hỏi.** Từ [#492](https://github.com/loveoverflowcom/vink/issues/492), câu trả lời
  `GET /auth/session` của phiên `active` mang `account` từ cùng một lần xác định principal, nên mỗi
  lần hỏi chỉ một round trip. Khi thiếu `account` (API cũ hoặc không đọc được tài khoản), client đọc
  thêm `/auth/session/account` và chỉ nhận nếu đúng principal vừa trả lời
  ([`SessionRead`](../../../packages/web-auth/src/session.rs)). Auth facts và `CurrentAccount`
  cùng được chấp nhận hoặc loại bởi một `CheckTicket`; notification scope đổi cho cùng principal
  là khóa fence mờ của projection nên vẫn tăng generation.

Nơi dùng nguồn này: avatar và vùng Tài khoản trong “Tôi”, Bàn viết (danh sách nháp, editor, thẻ
nháp), thảo luận và ghi nhận văn học trên trang đọc. Không view nào tự gọi `GET /auth/session`.

**Bàn viết và chân điều hướng [#308](https://github.com/loveoverflowcom/vink/issues/308).**
Trang danh sách chỉ gọi `/api/v1/author/works` khi có scope principal hoạt động đã xác nhận. Sau
hydration, danh sách riêng chờ hai round trip (phiên kèm tài khoản, rồi danh sách) thay vì ba;
số đo ở [Web Performance](../../engineering/web-performance-baseline.md#bàn-viết-sau-hydration-492).
Mỗi scope sở hữu ô tìm, danh sách và các lượt đọc của mình. Lỗi kết nối cùng scope có thể thử lại
với ô tìm hiện tại. Khi lượt đọc bị từ chối quyền, trang dừng hiển thị danh sách trong lúc đối soát phiên.
Khi môi trường mở đăng nhập, nút **Đăng nhập** ở Bàn viết dẫn đến `/me?next=/desk`.
Sau khi xác nhận principal hoạt động, trang đưa người vừa đăng nhập hoặc vừa đặt bút danh về
Bàn viết. Khi môi trường đóng đăng nhập, khách có lối sang Khám phá. Mục tài khoản ở chân rail
và thanh dưới dẫn tới `/me`. Thành viên đã xác nhận mới có các lựa chọn Giao diện tại đây.

**Form R2 trong Tôi [#327](https://github.com/loveoverflowcom/vink/issues/327).** `account::AuthEntry`
là điểm gắn duy nhất của form khách/bút danh trên trang: đọc `Session::standing` và epoch của
cùng tab, không nhận trạng thái phiên từ host. Đổi bước chủ động hủy form cũ; refresh nền cùng
standing/epoch không dựng lại input. CHOICE-01: dùng một view chung bọc các owner form hiện có,
gồm cả đường đọc lại phiên sau lỗi, chia sẻ dispatch, AuthGate và input state. Từ
[#576](https://github.com/loveoverflowcom/vink/issues/576), bỏ điểm nhảy Giao diện của #483 khỏi
các trạng thái Auth. Giao diện đọc quyền từ cùng `SessionOwner` và trở về mặc định khi lượt đọc
mới nhất tạm thời không xác nhận được phiên. Các trạng thái Auth vẫn giữ cơ chế bảo toàn form.
Scenario `password` và `standalone` đi qua phiên thật để kiểm vùng cài đặt, dữ liệu lưu theo tài khoản
và chuỗi đăng nhập/đăng xuất. [LayoutSpec](../../design-system/appearance-preferences.md).
Reader [#328](https://github.com/loveoverflowcom/vink/issues/328) gắn cùng view trong
[host nhận xét](../../../apps/vink-web/src/pages/discussion/auth.rs). #615 dùng chung cột,
logo, kiểu chữ, trường `Underline` và hành động với `/me`. Tiêu đề theo mục đích, cỡ Reader
và nút Đóng thuộc overlay. Thấm, Ưng, Lưu và Gửi mở cùng overlay từ Reader.
Khách soạn nhận xét gốc và trả lời bằng cùng nút Gửi như thành viên. Kích hoạt Gửi mở Auth kể cả khi ô trống và gate đóng. Mode, đích trả lời, IME và lượt gửi đang xử lý vẫn được kiểm trước thao tác. Auth hiển thị form, bước Chọn bút danh hoặc lý do chưa mở đăng nhập theo trạng thái phiên và gate.
Composer phân luồng qua `SendIntent`. Quyền ghi vẫn phải qua `DiscussionController::begin`
và kiểm tra từ App. Khi máy chủ từ chối phiên, đọc lại qua SessionOwner để hành động Gửi tiếp
theo dùng scope đã xác nhận. Reader giữ DOM của ô soạn. Sheet/dialog chỉ giữ điểm gọi
và vị trí cuộn; AuthGate giữ lane cho request kể cả khi view đã đóng. Thành công chờ
`SessionOwner` đối soát principal và `DiscussionController` nhận đúng scope rồi mới trả focus
về ô soạn. Khi hủy, trả focus về Gửi hoặc ô soạn nếu trigger đã biến mất. Nhận scope mới ngay
trong overlay đọc lại phần riêng và quyền, không tự làm rơi trang bình luận đã tải. Không lưu bền nháp hoặc tự gửi/replay. [LayoutSpec Reader](reader-authentication-design.md).

## 2. Luồng

1. **Tạo tài khoản (3 bước trên cùng URL)** tách rõ 3 vòng đời:
   - *Bước 1/3 (Email):* `POST /api/v1/auth/password/register/challenges` trả `202` thống nhất kèm cookie
     `__Host-vink_register` (không lộ email đã đăng ký).
   - *Bước 2/3 (Xác minh email):* `POST /api/v1/auth/password/register/verify` xác minh và tiêu thụ ngay OTP 6 số
     (hạn 10 phút, tối đa 5 lần thử). Nếu email đã có tài khoản, máy chủ trả `409 email_already_registered` sau khi
     chủ hộp thư đã chứng minh quyền truy cập để dẫn sang *Đăng nhập* / *Dùng mã email*. Nếu email chưa có tài khoản,
     máy chủ cấp phiên đăng ký cố định 30 phút qua cookie `__Host-vink_reg_session` (`Secure; HttpOnly; SameSite=Strict`).
   - *Bước 3/3 (Tạo mật khẩu):* `POST /api/v1/auth/password/register` nhận `email` và `password` (10–128 ký tự
     sau NFKC theo `O-12@r5`, không gửi `username`) cùng cookie `__Host-vink_reg_session`, tạo tài khoản, lưu credential, tiêu thụ
     phiên đăng ký và cấp phiên đăng nhập trong cùng giao dịch PostgreSQL. Biểu mẫu đặt một `<input type="email" name="email" autocomplete="username" readonly tabindex="-1" aria-hidden="true">` (ẩn bằng mắt qua `.vk-ui-visually-hidden`) ngay trước ô mật khẩu cho trình quản lý mật khẩu. Nếu phiên hết hạn hoặc cookie thuộc email khác do đổi tab (`409
     registration_session_expired`), form giữ mật khẩu trong bộ nhớ DOM và cho xác minh lại email
     ngay tại chỗ rồi đưa focus về nút *Tạo tài khoản* (không tự gửi). Đổi email (nút *Đổi*, `aria-label="Đổi email"`) gọi
     `DELETE /api/v1/auth/password/register/session` để hủy bằng chứng cũ phía máy chủ. Web chờ `204` rồi mới
     xóa dữ liệu và mở lại Bước 1. Khi mất phản hồi, Web giữ form và cho thử lại.
   - **Đăng nhập** bằng mật khẩu gửi `email` (hoặc `username` cũ khi chuỗi không chứa `@`, không gợi ý trên UI) và `password` (`POST /api/v1/auth/login`). `already_signed_in` đọc lại phiên
     hiện có; `invalid_credentials` hiện “Email hoặc mật khẩu không đúng.”, giữ email, xóa ô mật khẩu, focus ô mật khẩu và không yêu cầu làm mới phiên.
2. **Dùng mã email** giữ hai bước xin mã (`202`: yêu cầu được ghi nhận) và nhập mã (`POST /api/v1/auth/sign-in/complete`).
   Hạn lấy từ `expires_at`; mã sai cho nhập lại, mã đóng yêu cầu xin mã mới. Trên deployment bật mật khẩu (`native`),
   nếu email chưa có tài khoản, máy chủ tiêu thụ OTP, cấp cookie `__Host-vink_reg_session` 30 phút và trả
   `registration_required` để Web chuyển thẳng sang *Bước 3/3 (Tạo mật khẩu)*; tài khoản chỉ dùng mã email hiện
   có vẫn đăng nhập bình thường.
3. **Hoàn thiện hồ sơ — bút danh lần đầu.** Server trả `NeedsPrincipal` thì hiện màn riêng (*Bạn muốn mọi người gọi mình
   là gì?*, ô *Họ tên hoặc bút danh*, nút *Tiếp tục*, không hiện stepper đăng ký); `POST /auth/principal` lặp lại trả
   cùng principal. Chỉ `Active` có lối vào Bàn viết.
4. **Đăng xuất** chỉ được xác nhận khi nhận `204` đúng hợp đồng. Nếu máy chủ không xác nhận,
   nút và thông báo thử lại vẫn hiện trong phiên còn hiệu lực; một lần đọc lại có thể cho thấy
   cookie đã đổi. Không báo thành công dựa trên lỗi hoặc timeout.

## 3. Lỗi và đối soát

Thông điệp do Web viết; không hiện nội dung lỗi thô từ API. Lỗi trường, sai thông tin đăng nhập,
mất phiên, khóa/đình chỉ, giới hạn lượt thử, phương thức chưa cấu hình và dịch vụ tạm thời không
khả dụng có cách xử lý riêng. `429` có `Retry-After` chặn thao tác tương ứng tới hết thời gian chờ
kể cả khi đổi form; `501 authority_not_configured` chỉ áp dụng cho phương thức vừa dùng.

- **Bộ gõ đang ghép ký tự.** Bấm gửi sẽ đưa tiêu điểm về ô đang gõ và hiện hướng dẫn.
  Kết thúc ghép hoặc sửa bằng một lần nhập đã xác nhận sẽ bỏ hướng dẫn. Web chờ người dùng gửi lại.
- **Sửa ô trong lúc chờ.** Nếu lỗi trả về thuộc giá trị trước khi sửa, biểu mẫu vẫn mở sẽ báo lần
  gửi trước chưa thành công và mời kiểm tra lại. Web so phiên bản của ô nên gõ lại đúng ký tự cũ
  cũng có phản hồi. Không lưu bản sao mật khẩu hoặc mã để so sánh.
- **Đăng ký mất ACK:** có thể tài khoản đã được tạo dù GET phiên còn là khách. Có thể kiểm tra
  phiên hoặc chuyển sang đăng nhập với tên vừa chọn; không lặp POST tự động.
- **Đăng nhập mất ACK:** đọc lại phiên; nếu vẫn là khách, người dùng có thể chủ động thử lại sau
  đối soát. Sai mật khẩu không đi qua đường này.
- Lỗi cho phép sửa tại chỗ giữ dữ liệu trong form đang mở. Đổi mode, đóng disclosure, rời trang,
  thành công hoặc đổi phiên thì hủy form tương ứng.


## 4. Chữ đã gõ và tách dữ liệu giữa tài khoản

`text_survives(typed_as, now)`: chữ ở lại trang khi vẫn là **cùng một người** — khách rồi đăng
nhập, phiên hết, đúng tài khoản đó đăng nhập lại. Chữ **không bao giờ** sang tài khoản khác, kể cả
khi giữa hai tài khoản có một lúc đăng xuất.

| Tình huống | Hành vi |
|---|---|
| Phiên hết khi đang viết nháp | Editor giữ nguyên chữ; lưu báo “Phiên đăng nhập đã hết”; đăng nhập lại đúng tài khoản rồi lưu lại là thành công. Không tự lưu vào storage |
| Đăng xuất ở tab khác | Tab đang viết giữ chữ chưa lưu, chuyển sang trạng thái khách |
| A → B trên cùng trình duyệt | Mọi tab: danh sách nháp và thông báo của A rời màn hình ngay khi scope đổi; editor được dựng lại từ lần đọc của B (chữ của A và mọi câu trả lời còn trên đường đi theo editor cũ); nháp của A trả `404` cho B |
| Câu trả lời của A về muộn | Bị bỏ vì khác scope; không cập nhật dữ liệu riêng tư của B |
| Thảo luận/ghi nhận văn học | Chữ bình luận ở lại cho cùng người; lệnh đang bay hoặc chưa chắc không còn được theo dõi và không bao giờ replay dưới phiên khác; receipt bị bỏ; số đếm và trạng thái riêng được đọc lại |
| Reload | Trạng thái dựng lại hoàn toàn từ server |

Xem [kiểm kê hành động Auth Product Web](authentication-actions.md) cho #625.

## Kiểm chứng

`cargo xtask verify web` có thêm bước **Auth Web**: dựng database và role Identity tạm
(`vink_verify_web_identity`), chạy `vink-identity migrate` + `serve` thật với
`VINK_IDENTITY_AUTHORITY=email-code` và outbox cục bộ, chạy App thật **không** có
`VINK_DEV_PRINCIPAL`, rồi lái Chrome qua
[`auth-smoke.mjs`](../../../apps/vink-web/e2e/auth-smoke.mjs). Mã được đọc từ file outbox
(`X-Vink-Code`), không qua mail thật.

| Kịch bản | Nguồn câu trả lời |
|---|---|
| Khách: SSR, “Tôi”, Bàn viết không lộ dữ liệu riêng | Thật |
| Người mới: xin mã, nhập mã, bút danh, reload giữa chừng, gửi lặp tạo principal → cùng principal | Thật |
| Tạo, lưu, reload, đọc lại nháp | Thật |
| Mã sai → `422`; sau 5 lần → `409` và xin mã mới | Thật |
| `429` kèm `Retry-After` (giới hạn theo mạng của App) | Thật |
| `501`, `503` khi xin mã (địa chỉ được giữ) | **Dựng** bằng `Fetch.fulfillRequest`, có nhãn trong log |
| Đăng xuất `503` → “chưa hoàn tất”, phiên vẫn còn | **Dựng** |
| Đăng xuất `204`; tab khác giữ chữ chưa lưu, lưu báo hết phiên | Thật |
| Người cũ quay lại: cùng principal, lưu lại thành công | Thật |
| A → B với hai/ba tab, câu trả lời của A bị giữ rồi thả muộn, reload | Thật (câu trả lời thật bị giữ ở trình duyệt) |
| Reader #328: modal/Back/Escape, mã sai, đóng khi phản hồi thành công tới muộn, bút danh, giữ cả hai ô soạn, chỉ một POST nhận xét sau khi bấm Gửi | Chrome + App/Identity/PostgreSQL thật; dữ liệu khởi tạo gồm nhận xét công khai và một bài đã khóa nhận xét |

Auth R3.1 [#559](https://github.com/loveoverflowcom/vink/issues/559) dùng
`cargo xtask verify web --scenario auth --scenario password --scenario standalone`. Chrome chạy
với App, Identity và PostgreSQL scratch. Các scenario kiểm Reader (nhận xét, Lưu) và `/me`,
hình học, tương phản, đổi mode bằng bàn phím không gửi request Auth, đăng ký, mã email,
bút danh, focus và phản hồi lỗi. Dùng `--capture full` để đối chiếu ảnh. Ma trận khách
dùng cỡ chữ mặc định 100%, fixture cho CSS 125% của Product và stress cỡ chữ gốc 200% riêng.
[LayoutSpec](password-authentication-design.md) dẫn tới preview đã duyệt.

Nguồn của nhóm hành động là `GuestAuth` và [Button](../../../packages/ui-system/leptos/src/action.rs).
CSS Auth giới hạn hình học trong `.vk-auth-entry`; Filled, Tonal, Text và focus dùng recipe chung.
Trang Tôi và Reader dùng `Underline` cho đăng nhập, đăng ký, mã email, khôi phục và
bút danh. Phép kiểm giao diện đo tương phản của đường đáy với nền trang hoặc dialog
ở cả hai theme. Form xóa tài khoản dùng `AuthTonal` và vành focus/lỗi theo #848.
Reader giữ native `dialog` với CSS sheet.
Điểm vào xóa Active thuộc Quản lý tài khoản (`/settings/account`, #718). Hồ sơ bị đình chỉ
giữ liên kết hỗ trợ. Người đã đăng xuất dùng đường dẫn chuyên biệt hoặc Quản lý tài khoản.
Chế độ `/settings/account/delete` trong `Me` sở hữu mount của `AccountDeletion` qua các thay đổi
standing để đọc lại biên nhận trên cùng trang. Session/AuthGate vẫn sở hữu kiểm tra epoch và
ủy quyền. [LayoutSpec xóa tài khoản](account-deletion-design.md).

### Lỗi và khôi phục Auth Product Web

`202` xác nhận đã tiếp nhận yêu cầu gửi mã, cặp địa chỉ và mục đích đi cùng challenge riêng.
Outbox giao thư độc lập. Giờ hiển thị là gợi ý cho người đọc. Identity dùng đồng hồ PostgreSQL
và kiểm proof tại giao dịch. Việc đọc lại phiên dưới đây là GET có giới hạn thời gian.

| Bước và tình huống | Identity / App HTTP → Web | Phản hồi và dữ liệu |
| --- | --- | --- |
| Xin mã đăng ký, đăng nhập, đặt lại mật khẩu | Outcome đã nhận → `202` + cookie proof; email sai → `422 validation_failed/email` → `InvalidEmail` | Nêu yêu cầu đã được ghi nhận. Báo lỗi tại email, sửa địa chỉ và gửi theo thao tác rõ ràng. |
| Mã đăng ký sai định dạng, hoặc đúng định dạng nhưng sai mã | Mã sai định dạng do App từ chối `422 validation_failed/code` → `InvalidCode`; Identity trừ lượt cho mã sai còn lượt → `422 code_rejected` → `CodeRejected` | Lỗi ở ô mã; cho sửa. Giữ chữ số 0 đầu, bỏ khoảng trắng khi gửi. |
| Mã không thể dùng cho đăng ký | Thiếu hoặc trùng cookie ở App, hoặc Identity từ chối proof sai địa chỉ/mục đích, hết hạn, đã dùng hay hết lượt → `409 challenge_closed` → `ChallengeClosed` | Xóa mã cũ, cho xin mã hoặc đổi email; không suy ra nguyên nhân từ mã lỗi. |
| Mailbox đã thuộc tài khoản (phát hiện ở Bước 2 sau khi xác minh OTP) | Chỉ OTP hợp lệ mới đến bước kiểm email. Identity giữ chủ cũ, tiêu thụ OTP và trả `email_already_registered` → App trả `409 email_already_registered` → `EmailAlreadyRegistered` | Hiện thông báo rõ email đã có tài khoản kèm lựa chọn *Đăng nhập* hoặc *Dùng mã email*. Không cấp phiên hoặc nối lại tài khoản. |
| Phiên đăng ký 30 phút hết hạn trước khi gửi Bước 3 | Cookie `__Host-vink_reg_session` thiếu hoặc hết hạn/đã dùng ở Identity → App trả `409 registration_session_expired` → `RegistrationSessionExpired` | Giữ nguyên mật khẩu trong bộ nhớ form (không lưu storage), mở khối *Xác minh lại email* ngay tại Bước 3; xác minh lại xong đưa focus về *Tạo tài khoản* và không tự gửi. |
| Mật khẩu không đúng quy tắc đăng ký | `invalid_password` (10–128 ký tự sau NFKC, từ chối mật khẩu phổ biến) → `422 validation_failed` có field → `InvalidPassword` | Web kiểm tra độ dài trước khi gửi (“Mật khẩu cần 10–128 ký tự.”) và hướng dẫn chọn cụm từ khác nếu máy chủ từ chối mật khẩu đủ dài. Lỗi phản hồi cũ không gắn vào giá trị đã sửa. |
| Đăng nhập mật khẩu sai, hoặc email hay tên không khớp tài khoản có mật khẩu | Cùng refusal từ Identity → `401 invalid_credentials` → `InvalidCredentials` | Hiện “Email hoặc mật khẩu không đúng.” phía trên nút Đăng nhập, giữ email, xóa mật khẩu và focus ô mật khẩu; người dùng sửa và tự gửi lại. |
| Mã đăng nhập sai, proof đóng, hoặc email mới cần đặt mật khẩu | `invalid_code` / `challenge_closed` → `422 code_rejected` / `409 challenge_closed`; email mới trên deployment bật mật khẩu → `200 {state: "anonymous", registration_required}` + `__Host-vink_reg_session` | Báo ở ô mã khi còn lượt. Proof đóng quay lại bước xin mã. Tài khoản cũ đăng nhập bình thường; email mới chuyển thẳng sang Bước 3 (*Tạo mật khẩu*). |
| Đã có phiên hợp lệ, hoặc phiên cần xác minh lại | App trả `409 already_signed_in` ở đăng ký, hoặc `401 unauthenticated` khi thao tác cần phiên → `AlreadySignedIn` / `Unauthenticated` | Kiểm tra cookie thật. Khách có cookie cũ vẫn được xác minh lại theo guard hiện hành. |
| Tài khoản bị khóa, principal đình chỉ hoặc quy tắc thao tác từ chối | `403 account_disabled`, `principal_suspended` hoặc `forbidden` giữ nghĩa riêng | Giải thích ở form. Đường kiểm tra/xóa trong trạng thái đình chỉ giữ thẩm quyền riêng. |
| Quá giới hạn hoặc phương thức đóng | `429 rate_limited` → `RateLimited`; `501 authority_not_configured` → `NotOpen` | Đếm theo `Retry-After` hợp lệ khi có, còn lại nhắc thử sau. Hết chờ không tự gửi. Nêu đúng phương thức chưa mở. |
| Không xác nhận được kết quả ghi | `503`, deadline/offline/abort hoặc phản hồi thành công sai schema → `Unavailable`, `Network`, `Unexpected` | Với đăng nhập/hoàn tất đăng ký, đọc lại phiên rồi cho người dùng chọn kiểm tra hoặc đăng nhập. Phiên khách không chứng minh đăng ký thất bại. Không tự gửi lại. Khi resend chưa rõ, bỏ mã cũ và giữ địa chỉ email trong cùng bước. |
| Đọc phiên | `Unknown`, `Anonymous`, `NeedsPrincipal`, `Active`, `Suspended`, `Unavailable` qua `SessionOwner` | Tài khoản và Reader giữ form khi đối soát nền xác nhận cùng phiên. Pending hiện trong khi đọc; lỗi có retry. Reader không phát lại thao tác Gửi hoặc Lưu. |

Baseline R5 là #626 cho đăng ký bắt buộc email xác minh và #604 cho Notifications/Appearance.
Các sửa bố cục #559, #585, #588–590 giữ thứ tự hành động, câu chữ, quyền và các hướng danh sách.
[#714](https://github.com/loveoverflowcom/vink/issues/714) thay riêng presentation khách của #588:
hồ sơ public luôn hiện **Theo dõi**. Link native dẫn đến `/me?next=…` với đích canonical an toàn.
Cổng đóng được giải thích ở Auth sau khi kích hoạt. Sau đăng nhập, Auth trở về hồ sơ và giữ nguyên cạnh Follow.
Mẫu tóm tắt danh tính chung nằm ở UI System. `AuthorByline` dùng nó cho byline, kết quả tìm kiếm,
gợi ý và người theo dõi. Tài khoản, hồ sơ, heading danh sách và người đã Thấm dùng cùng class.
Câu thông báo ghép tác giả với hành động và tên trong ngữ cảnh đọc được giữ đầy đủ.
[LayoutSpec tóm tắt danh tính](../../design-system/application-layout.md#tóm-tắt-danh-tính-r5-605).

Cơ chế thuần có unit test trong `vink-web-auth` (`cargo test -p vink-web-auth`), không cần Leptos,
browser hay PostgreSQL; policy Product có test trong `session.rs` (`cargo test -p vink-web --lib --features ssr`).
Golden JSON phiên do App sở hữu; serializer App, decoder package và projection Product cùng đọc
`auth.session.active_account*.json`.

### AUTH-PASSWORD-WEB-01

Phase `auth-password` trong cùng lệnh dùng [runner Chrome](../../../apps/vink-web/e2e/auth-password-smoke.mjs),
App DB riêng `vink_verify_web_password_auth` và Identity `native` trên scratch PostgreSQL. Không
có principal mẫu; mã đến outbox cục bộ. Phase email-code ở trên vẫn chạy độc lập, thêm ca thực
`501` khi thử mật khẩu trên deployment chỉ có email. Backend cũng có ca từ chối khi chỉ bật
password; trình duyệt chưa có phase riêng cho mode đó.

| AC | Cách kiểm và ranh giới |
|---|---|
| 01–02 | Chrome: đăng ký, bút danh, tạo/lưu/reload nháp; login giữ principal và nháp; sai mật khẩu là lỗi chung, không đọc lại phiên; `503` đăng xuất được dựng, `204` là thật |
| 03–04 | Chrome: đọc lại nháp của tài khoản mã email, xác nhận Cài đặt sạch trên cả hai loại tài khoản; nháp người khác trả `404`. Lane `postgres`: cùng subject qua hai phương thức, guard `already_signed_in`, quyền, expiry/reuse/wrong purpose, logout/disable, giao dịch cạnh tranh |
| 05–06 | Chrome: giữ và thả phản hồi login thật sau đổi mode, đăng ký/login mất ACK sau khi App đã xử lý, và logout/login cùng principal ở tab khác. Ca đăng ký không có cookie dọn cookie thử ở CDP để mô phỏng đúng ranh giới; không thay kết quả ghi bằng response giả. Hồi quy mã email giữ thêm ca A → B và nháp riêng |
| 07–09 | Chrome: giá trị DOM không có sự kiện input, NFC/NFD, ký tự bổ sung, khoảng trắng, reveal/keyboard/IME mô phỏng; fixture và unit cho lỗi/đối soát; `429` thật trong phase email, `429` dựng cho nút mật khẩu. Lane `postgres` kiểm Unicode, raw byte cap, legacy hash, Origin/cookie/no-store và không log secret |
| 10 | Chrome: bàn phím và reduced motion; ma trận 320/390/1280 CSS px × sáng/tối × chữ gốc 100/200%; xem báo cáo chạy và ảnh local trong `target/verify-web/screenshots` |

#492 dùng cùng phase cho Bàn viết: một document load đọc phiên đúng một lần, không gọi
`/auth/session/account` và chỉ gọi danh sách sau khi phiên trả lời. Tab thứ hai giữ câu trả lời
Active thật của A trong lúc trình duyệt chuyển sang cookie của B; cả hai tab chỉ hiện nháp của B và
câu trả lời muộn của A bị bỏ. Đình chỉ B bằng fixture SQL đóng Bàn viết, gỡ hàng và không đọc danh
sách. Tài khoản bị Identity khóa cho kết quả như phiên bị thu hồi: ca `401` muộn ở `expiredDesk`.

## Giới hạn

- Loopback và Chrome headless; chưa kiểm HTTPS thật, edge/WAF, mail thật, Safari/Firefox,
  trình quản lý mật khẩu thật, IME tiếng Việt cấp hệ điều hành, screen reader hoặc thiết bị thật.
- Không có CMP/native auth hay đổi mật khẩu/username/email. Khôi phục mật khẩu có code, đóng ngoài fixture.
  D-05 vẫn Provisional; production vẫn khóa mặc định.
- Các view nháp còn đọc nối tiếp: lần đọc mới có thể đợi câu trả lời cũ đến hạn; dữ liệu danh
  sách thuộc scope cũ bị gỡ. Thảo luận đã có cơ chế bỏ lượt đọc riêng cũ khi đổi scope
  ([Reader reads](../discussion/web-reads.md)).

## Email tài khoản (#607)

Khi mở cài đặt, Web đọc `GET /api/v1/auth/email` theo principal và epoch của phiên hiện tại. Hàng Email hiển thị địa chỉ đã xác minh, cũng áp dụng với tài khoản chỉ dùng mã. Xem [LayoutSpec](password-authentication-design.md) và [hợp đồng App](../../../services/vink-app/contracts/http/v1/README.md#sign-in-d-05). Luồng thêm email sau đăng ký của #329 chỉ còn là bằng chứng lịch sử.

## Đặt lại mật khẩu (#181, phần còn lại của #329)

[Đặc tả Web → App → Identity](password-recovery.md) và [LayoutSpec](password-recovery-design.md) sở hữu luồng riêng. Source đã có fixture và ba thao tác reset `/api/v1/auth/password/reset/{challenges,complete,status}`; Web dùng form Auth R6. App/Identity mặc định đóng các thao tác, không suy production mở hay có quyền deploy. Tài khoản chỉ dùng mã email không nhận mật khẩu đầu tiên qua reset (#703). O-11@r1 OPEN; [O-11@r3](../../decisions/proposals/account/O-11.r3.toml) PENDING cho chính sách phiên sau reset. O-12@r5 PRODUCT_CONFIRMED, D-05 PROVISIONAL. Tra [Accounts](README.md) cho current/head. [Đặc tả trước khi có runtime reset](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/domains/accounts/web-authentication.md#L264-L269).
