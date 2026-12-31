# Vận hành xác thực (D-05) — runbook

**Trạng thái:** D-05 **Provisional** ([ADR](authentication-authority.md)). Đường gửi production
là Resend HTTPS API; kết quả SMTP cũ không chứng minh API mới. Tài liệu mô tả cấu hình và rollback; không phải bằng chứng đã bật production.

**Tài khoản bot** dùng [runbook riêng](bot-operations.md) để cấp và xoay token, xử lý lộ token,
đình chỉ và thu hồi bài. [Chốt nâng cấp và phục hồi](../../../infra/production/README.md#nâng-cấp-và-quay-lui-bot)
áp dụng trước khi thay image hoặc mở cổng.

## 1. Luồng và owner

| Bước | Owner | Bảo đảm |
| --- | --- | --- |
| `POST /api/v1/auth/sign-in/challenges` | App | Kiểm `Origin`; đếm theo mạng nguồn (10/15 phút) trong DB App **trước** khi gọi Identity; lỗi đếm = `503` |
| Phát challenge | Identity | Trần theo địa chỉ (3/15 phút), theo tài khoản (3 lần đổi email/giờ), toàn cục (200/10 phút); challenge + ý định gửi commit **cùng** transaction |
| Gửi mã | Worker trong `vink-identity serve` | Claim `SKIP LOCKED` + lease 45 s; gửi ngoài transaction; tối đa 5 lần, backoff 5→60 s; HTTP `5xx` thử lại, tôn trọng `Retry-After` nếu còn hạn; mã hết hạn/đã dùng bị hủy; trạng thái cuối xóa mã |
| `POST …/sign-in/complete` | App → Identity | Đếm theo mạng (30/15 phút); 5 lần sai đóng challenge; phiên mới thay phiên cũ của trình duyệt (thu hồi phiên cũ) |
| Mỗi request riêng tư | App → Identity | `verify-credential` + binding + đình chỉ; Identity/DB không trả lời = `503`, không bao giờ ẩn danh |
| Mỗi lệnh ghi được bảo vệ | App (PostgreSQL) | Fence đình chỉ tại commit: nháp, tag, bình luận (gửi/xóa), chế độ bình luận, kiểm duyệt, ghi nhận |

Worker xử lý **at-least-once**; lần thử lại giữ payload và `Idempotency-Key` theo delivery ID.
Timeout không chứng minh provider chưa nhận. Resend giữ khóa [24 giờ](https://resend.com/docs/dashboard/emails/idempotency-keys),
không bảo đảm exactly-once. `202` từ Vink nghĩa là đã ghi ý định gửi; `sent` nghĩa là provider
chấp nhận, không phải thư đã tới hộp thư.

## 2. Cấu hình production

### Identity (Resend HTTPS API)

```dotenv
VINK_IDENTITY_AUTHORITY=native
VINK_IDENTITY_MAIL_TRANSPORT=resend-api
VINK_IDENTITY_RESEND_API_KEY_FILE=/run/secrets/vink-resend/api-key
VINK_IDENTITY_RESEND_FROM=no-reply@your-verified-domain
# Tùy chọn: VINK_IDENTITY_RESEND_TIMEOUT_SECONDS=10 (1–30)
#           VINK_IDENTITY_RESEND_PROXY=http://vink-resend-egress:3128
```

Cấp [key chỉ quyền gửi](https://resend.com/docs/dashboard/api-keys/introduction), giới hạn cho
[domain đã xác minh](https://resend.com/docs/dashboard/domains/introduction) của từng môi trường.
File nằm ngoài repo (`0600`), mount chỉ đọc, chỉ tiến trình Identity đọc được. Client gửi
`POST https://api.resend.com/emails`, xác minh TLS; không fallback SMTP hay `local-outbox`.
Khởi động kiểm cấu hình cục bộ, readiness không chứng minh DNS/egress, credential hoặc email đến.

Xem hướng dẫn [test](../../../infra/test/README.md) và [production](../../../infra/production/README.md)
để tách môi trường, mạng egress và secret.
Giữ `From` và mẫu thư ổn định khi còn delivery chờ; worker không gửi lại payload đã đổi.

### App

```dotenv
VINK_PROFILE=production
VINK_IDENTITY_SOCKET=/run/vink/identity.sock
VINK_IDENTITY_SERVER_UID=<uid của vink-identity>
VINK_TRUSTED_PROXIES=<IP/CIDR của reverse proxy>   # để trống nếu App nhận kết nối trực tiếp
VINK_AUTH_SIGN_IN=disabled                          # mặc định ở production; xem §3
VINK_AUTH_GOOGLE=disabled                           # giữ tắt đến khi đủ điều kiện §3.2
# VINK_STAFF_ORIGIN / VINK_STAFF_SIGN_IN: chưa đặt trước gate Q14 (#747); xem staff-session.md
```

`VINK_TRUSTED_PROXIES` chỉ được chứa proxy **của mình**; proxy phải **nối thêm** địa chỉ client vào
`X-Forwarded-For` (không chuyển nguyên header client gửi). App lấy hop không tin cậy ngoài cùng bên
phải; header `Forwarded` (RFC 7239) không được đọc. Đặt sai (tin cả Internet, ví dụ `0.0.0.0/0`)
cho phép client tự chọn bucket — khi đó giới hạn theo mạng mất tác dụng, chỉ còn trần của Identity.

## 3. Khóa kích hoạt

Production mặc định `disabled`. App trả `501 authority_not_configured` cho route tạo phiên;
phiên hiện hữu vẫn xác minh và đăng xuất được. Khi operator đặt `enabled` theo từng môi trường,
đăng nhập/đăng ký mở cho mọi người, không có invite hay allowlist. Đăng ký bằng
mật khẩu cần email đã xác minh (#607). Không tự đổi điều kiện O-11.

Thử trước trên một origin HTTPS cô lập với cơ sở dữ liệu, key và domain gửi riêng.
Vòng qualification này vẫn chạy được sau khi ngừng host test công khai theo
[quy trình Cloudflare/VPS](../../../infra/production/cloudflare-edge.md). Đối chiếu
mật khẩu, mã email, bút danh, Bàn viết và đăng xuất; kiểm SSR/hydration, cookie
`Secure`/`HttpOnly`/`SameSite`, CSRF, refresh và hai tab trên đúng origin HTTPS. Xem
[ADR §9](authentication-authority.md#9-blocker-trước-khi-accepted) cho các gate ngoài code.

### 3.1 Production username, mật khẩu và mã email

Ngày 22/11/2026, production ở image `a9d6a4f9` mở đăng nhập và đăng ký bằng username/mật khẩu,
sau đó bật mã email từ `no-reply@mail.vink.forum`. App dùng `VINK_PROD_AUTH_SIGN_IN=enabled`.
Identity dùng `native` qua overlay Resend. Worker dùng `disabled`. Đăng xuất thu hồi session ở
Identity. Trạng thái quyết định D-05 vẫn là `Provisional`.

Diễn tập cùng digest trên PostgreSQL scratch qua đăng ký mật khẩu, đăng nhập, đăng xuất, thu hồi
cookie, CSRF và sai mật khẩu. Trên HTTPS production, đăng nhập mật khẩu sai trả `401`, sai Origin
trả `403`, đăng xuất khách trả `204` với cookie hết hạn. Thử mã email thật tại `/toi`: thư vào
Inbox, mã tạo phiên đến bước đặt bút danh, đăng xuất và reload trả về màn hình đăng nhập.
Identity báo `resend_api` với hàng đợi rỗng sau phép thử.

Xem [bàn giao cấu hình production](../../../infra/production/production-handoff.md) để lấy lại
cấu hình VPS, khôi phục khóa từ Google Secret Manager và giữ overlay khi đổi image.
Để dừng cấp phiên mới, đặt `VINK_PROD_AUTH_SIGN_IN=disabled` rồi recreate riêng App bằng
cùng tập manifest và release env. Giữ Identity để phiên hiện hữu xác minh và đăng xuất.

#### Chuyển từ tên đăng nhập sang email ([#1355](https://github.com/loveoverflowcom/vink/issues/1355))

[USER-08@r4](../../decisions/proposals/account/USER-08.r4.toml) giữ thời gian chuyển của r3.
Identity và App ([#1357](https://github.com/loveoverflowcom/vink/issues/1357)), Web ([#1473](https://github.com/loveoverflowcom/vink/pull/1473))
và Admin ([#1413](https://github.com/loveoverflowcom/vink/pull/1413)) đã có mã đăng nhập bằng email.
Ngày merge và kết quả [nghiệm thu cục bộ](https://github.com/loveoverflowcom/vink/issues/1476) không xác lập ngày phát hành.

Trước khi bắt đầu [#1360](https://github.com/loveoverflowcom/vink/issues/1360), ghi đủ bốn mục của AC-01 vào issue.

1. **Mốc chung.** Ghi ngày Web và Admin bản mới cùng phục vụ trên production vào [#1358](https://github.com/loveoverflowcom/vink/issues/1358)
   và [#1359](https://github.com/loveoverflowcom/vink/issues/1359). Tính 30 ngày từ mốc này. Chỉ bỏ thời gian chờ nếu
   có bằng chứng đến mốc chung chưa người dùng thật nào đăng nhập được trên production bằng bất kỳ phương thức nào.
   Đăng nhập đã mở từ 22/11/2026. Thiếu số liệu hoặc không có lượt dùng tên cũ đều không chứng minh ngoại lệ.
2. **Phiên bản.** Đối chiếu biên nhận [phát hành Web](../../../infra/production/cloudflare-edge.md), SHA trong URL
   bundle do `/me` tham chiếu và `X-Vink-Asset-Revision` của chính bundle đó. Kiểm riêng [Admin](../../../infra/production/admin-edge.md),
   các instance App và Identity, alias và thời hạn cache. Xác nhận không còn phục vụ Web hay Admin cũ.
3. **Số lượt trong 7 ngày gần nhất.** Ghi hai đầu khoảng thời gian UTC, phiên bản và độ phủ. Chỉ lấy tổng lượt thành công,
   không lấy tên, email, mã tài khoản hay dòng log. Ở [Identity](../../../services/vink-identity/src/http.rs), đếm sự kiện
   `password sign-in authenticated and session issued` có `identifier=username` cho Product.
   Sự kiện này không bao gồm bước hai của Staff. Nếu một bản chưa ghi loại định danh, thiếu thời gian quan sát
   hoặc chưa có tổng tương ứng cho Staff, ghi rõ phần thiếu và để tổng chung là `UNKNOWN`.
4. **Ngày kết thúc.** Ghi lời đồng ý của chủ sản phẩm sau khi đã báo số lượt. Đổi thời hạn cần revision quyết định mới.
   Thiếu một mục thì giữ tương thích. Đợt A ngừng nhận và xóa giá trị, đồng thời cập nhật Quyền riêng tư.
   Chỉ sau khi xác nhận A đã thay hết các bản cũ mới sang đợt B bỏ cột và trường Protobuf.

##### Phát hành migration `20261228000000`

Migration bỏ `NOT NULL` ở `account_passwords.username` và chuyển bộ đếm lần sai sang khóa theo tài khoản. Nó giữ
nguyên mọi dòng và lấy khóa `ACCESS EXCLUSIVE` trên `account_passwords` và `password_login_attempts` trong lúc chạy.

1. Sao lưu, chạy `vink-identity migrate`, rồi thay Identity, rồi thay App. App mới cần Identity mới để đăng nhập
   bằng email. App cũ chạy được với Identity mới, và Web cũ chạy được với App mới.
2. Nếu Identity cũ còn chạy trên schema mới, hai bản dùng chung một bộ đếm: trigger `password_login_attempt_key` gắn
   tài khoản cho dòng do bản cũ ghi, và gắn tên cho dòng do bản mới ghi. Bản cũ đếm rồi mới ghi, nên có thể vượt 10
   bằng số request nó đang xử lý cùng lúc. `/health/ready` của bản cũ báo schema `diverged` và trả `503`, nên không giữ
   hai bản lâu và không rolling qua cổng readiness.
3. **Lùi binary:** ưu tiên giữ schema mới và chạy lại Identity cũ. Tài khoản không có tên khi đó chỉ vào được bằng mã
   email hoặc Google cho tới khi Identity mới chạy lại.
4. **Lùi schema:** chỉ chạy được khi mọi tài khoản còn tên đăng nhập. **Từ lúc có một dòng `username` là `NULL`, cột này
   không thể trở lại `NOT NULL`**, và
   [script rollback](../../../services/vink-identity/migrations-rollback/20261228000000_email_password_sign_in.down.sql)
   dừng với lỗi, không đổi gì. Không tự đặt tên giả để vượt qua bước này. Khôi phục bản sao lưu trước migration sẽ mất
   các tài khoản tạo sau đó.

### 3.2 Google cho Product Web

**Mặc định tắt.** Xem [overlay, tệp secret và hai proxy](../../../infra/auth-mail/README.md#google-cho-product-web)
và [điều kiện phát hành](google-sign-in.md#7-hiệu-suất-cấu-hình-và-phát-hành). Cấu hình mẫu
không xác nhận quyền, host, OAuth client, nội dung pháp lý hoặc môi trường thật.

#### Ma trận đối chiếu trước khi cấu hình (#1239)

Chủ dự án ghi riêng **bản được duyệt** cho từng môi trường. Người đối chiếu đọc lại Google
Auth Platform trong đúng project được giao, cấu hình phát hành và metadata của kho bí mật.
So sánh tại nguồn trước khi che. Dùng cùng bí danh cho cùng tài nguyên ở mọi hàng, kể cả
khi phát hiện dùng chung. Các bí danh D, S và P dưới đây chỉ minh họa cách ghi.
Ghi `UNKNOWN` cho trường thiếu dữ liệu, `NOT_RUN` cho phép kiểm chưa được giao hoặc chưa chạy.
Giữ ID thật, địa chỉ liên hệ, danh sách tài khoản và vị trí khóa trong hồ sơ riêng.

| Môi trường | Project / Web client / secret và phiên bản | Product và consent | Quyền và người liên hệ |
| --- | --- | --- | --- |
| Dev | D1 / D2 / D3@N | Host dev đã duyệt, nhóm thử dev | Chủ dự án, hỗ trợ, vận hành và quyền dev |
| Staging | S1 / S2 / S3@N | Host HTTPS cô lập, nhóm thử staging, chặn cả callback với người ngoài | Chủ dự án, hỗ trợ, vận hành và quyền staging |
| Production | P1 / P2 / P3@N | Chỉ host Product chính thức, không có origin hay redirect thử | Chủ dự án, hỗ trợ, vận hành và quyền production |

- **Tách môi trường.** Kiểm từng cặp project, Web client, host, secret gốc (bỏ phần phiên bản
  khi so trùng) và thư mục nguồn mount. Dừng nếu trùng hoặc khác bản duyệt, cả khi hai hàng
  bị đổi chỗ mà vẫn có ba bộ khác nhau. `test` là realm của overlay, không tự chỉ định host
  staging. So Web client với `VINK_IDENTITY_GOOGLE_CLIENT_ID` và kiểm nguồn mount theo
  [tiền tố của từng overlay](../../../infra/auth-mail/README.md#google-cho-product-web).
  Với issuer giả và outbox local, bỏ realm và dùng fixture, không cần client thật.
  Để thử [Google thật trên localhost](../../../infra/auth-mail/google-localhost.md), dùng
  Web client dev, outbox local và bản Identity mặc định, bỏ realm và fixture.
- **Branding và Audience.** Ghi tên, logo, email hỗ trợ, liên hệ nhận thông báo của Google,
  trạng thái xác minh, đối tượng, trạng thái xuất bản và nhóm tester đã được phép. Đối chiếu
  Authorized domains và quyền sở hữu trong Search Console cho mọi miền liên quan. Chỉ khai
  báo trang chủ, `/privacy` và `/terms` sau [duyệt và phát hành](legal-pages-design.md).
  Kiểm khách đọc được cả ba trang trên domain đã xác minh, trang chủ dẫn đến hai trang kia
  và liên kết trên consent mở đúng nội dung. Xem [yêu cầu của Google](https://developers.google.com/identity/verification/authentication-policy-compliance).
- **Clients và Data Access.** Chọn loại Web application. Luồng này không cần JavaScript
  origins. Chỉ đăng ký `https://<host-product>/api/v1/auth/google/callback`. Kiểm
  `VINK_PUBLIC_ORIGIN` đúng origin Product đã duyệt. Nối origin đó với đường dẫn callback
  rồi so [đúng từng ký tự](https://developers.google.com/identity/protocols/oauth2/web-server)
  với URI đã đăng ký và `VINK_IDENTITY_GOOGLE_REDIRECT_URI` của đúng overlay. Dừng nếu
  host, cổng, đường dẫn hay dấu `/` cuối khác nhau. Chỉ xin `openid email`. Loại mọi
  wildcard, host Staff, URL thử trên production hoặc scope bổ sung.
  [Identity](../../../services/vink-identity/src/google.rs) kiểm cú pháp và so tệp với cấu hình.
  Nếu cả tệp lẫn cấu hình cùng trỏ nhầm, cần bản duyệt độc lập để phát hiện.
- **IAM và secret.** Kiểm quyền thực tế kể cả quyền kế thừa. Người đối chiếu chỉ cần
  [OAuth Config Viewer](https://docs.cloud.google.com/iam/docs/roles-permissions/oauthconfig)
  cho phần OAuth. Kiểm riêng ai được sửa client và xoay khóa. Giới hạn quyền
  lấy giá trị ở đúng secret cho bên cấp tệp. Chỉ Identity đọc tệp đã mount. Với Secret Manager,
  [ghim phiên bản số](https://docs.cloud.google.com/secret-manager/docs/best-practices)
  theo dạng `projects/<project>/secrets/<name>/versions/<N>` trong hồ sơ riêng.
  Ghi lại cả phiên bản cũ và mới khi xoay, chỉ dùng bí danh trong báo cáo.

Để kiểm tra thay tệp bằng issuer giả trên loopback, chạy
`cargo xtask verify unit identity --filter deployment_checks_the_binding_at_startup_and_on_rotation`.
Ca này không kiểm project, quyền IAM hay cấu hình đã lưu ở Google.

#### Kiểm tra và vận hành

1. **Trước staging (#1239, #1246).** Kiểm ma trận trên và quyền của người giữ khóa.
   [Google cho phép ngoại lệ với phạm vi cơ bản](https://support.google.com/cloud/answer/15549945?hl=en).
   Với `openid email`, danh sách test user của External Testing không giới hạn người đăng nhập.
   Trước thử thật phải có kiểm soát riêng cho tester trên toàn host staging, gồm cả callback.
   Thử từ trình duyệt ngoài danh sách và kiểm từ chối trước khi tới App, sau đó kiểm tester
   được phép quay lại đúng phiên trình duyệt. Thiếu bằng chứng thì giữ tắt.
2. **Khả dụng.** Kiểm Identity `/health/ready`, `mail_transport=resend_api`, và
   `GET /identity/v1/capabilities` qua socket đúng UID. `operations.google=available` chỉ
   xác nhận cấu hình. Kiểm CONNECT và TLS riêng cho từng đích, sai listener phải bị chặn.
   Với quyền thử riêng, kiểm khách `GET /api/v1/auth/session` và nút ở `/me`. Cần cả
   `VINK_AUTH_SIGN_IN`, `VINK_AUTH_GOOGLE` bật và capability. App giữ kết quả khả dụng
   10 giây, không khả dụng 5 giây. Google lỗi mạng vẫn có thể hiện nút. Xác nhận mật khẩu
   và mã email thực sự cấp phiên đúng tài khoản trong lúc cắt riêng proxy Google.
3. **Theo dõi.** Chỉ ghi số đếm theo loại lỗi, độ trễ và tỷ lệ `429`, `503` hoặc kết quả
   `unavailable`. Che query, Location, cookie, body, mã, token, email và định danh trên edge,
   App, proxy, log, trace và mọi artifact. Mỗi mạng trong 15 phút có 15 lượt bắt đầu và
   30 lượt cho từng thao tác callback, xác nhận, hủy. Lượt và OTP tối đa 10 phút, 5 lần sai,
   vẫn áp dụng trần thư §1. Identity giới hạn 8 lượt I/O Google, 3 giây chung token và JWKS,
   tải lại vì khóa lạ tối đa một lần/phút, chờ 5 giây sau lỗi tải. Không phát lại code.
   Khi vượt giới hạn, callback trả về `google=limited`. Với `429`, đợi theo `Retry-After`
   nếu có, tránh gửi lặp hoặc tăng trần để xử lý lỗi mạng. Khi nhận `unavailable`, phân
   biệt nguyên nhân qua log Identity đã che dữ liệu.
   Với `google token endpoint is unreachable`, kiểm tra kết nối đến token endpoint.
   Với `google signing keys are unavailable`, kiểm tra cả kết nối lẫn phản hồi JWKS.
   `google client secret was refused` báo lỗi tệp sau khi xoay (trường `reason` không chứa giá trị).
   `google token endpoint refused the exchange` báo từ chối đổi mã, kèm mã HTTP.
4. **Ngắt và hủy.** Đặt đúng `VINK_TEST_AUTH_GOOGLE` hoặc `VINK_PROD_AUTH_GOOGLE` về
   `disabled` và tạo lại từng App với [cùng bộ tệp](../../../infra/auth-mail/README.md#giữ-nguyên-bộ-tệp-khi-phát-hành-và-phục-hồi).
   Restart đơn thuần không nạp cờ mới. Đọc lại đúng cờ trong từng App, giữ nguyên sign-in
   chung, Identity và Resend. Kiểm tra khách không thấy nút, không thể bắt đầu hay xác
   nhận lượt mới và callback không cấp phiên. Hủy từ trình duyệt
   giữ cookie qua `DELETE /api/v1/auth/google` cùng Origin, kể cả khi cờ tắt. Cần `204`,
   sau đó kiểm hai cookie Google đã được xóa. Nếu `429` hoặc `503`, giữ cookie để thử
   hủy lại, không gửi lại mã. Hủy có thể thu hồi phiên vừa cấp của lượt đó.
   Chờ request đang chạy kết thúc và mọi lượt cũ hết hạn, kiểm không còn lượt hay proof
   còn hiệu lực trước khi mở lại. Cờ tắt không tự thu hồi phiên đã giao hay gỡ liên kết.
   Khi cần ngắt egress, chỉ dừng listener Google. Kiểm lại phiên cũ, logout và cả hai lối cũ.
5. **Xoay khóa.** Người có quyền [tạo secret mới trên cùng client](https://support.google.com/cloud/answer/15549257?hl=en)
   rồi lưu thành phiên bản mới trong kho. Nếu cả hai vị trí đã dùng, đối soát trước khi
   bỏ bản không còn sử dụng. Kiểm bộ tham chiếu, UID, mode và mount. Tạo tệp tạm cùng
   thư mục với quyền đúng ngay khi tạo rồi đổi tên nguyên tử. Kiểm lại UID trong container,
   mode `0600` và mount chỉ đọc. Identity đọc lại tệp mỗi lần đổi mã. Trên từng instance,
   khi được phép, dùng lượt mới để kiểm đổi mã và cấp phiên. Chỉ ghi thời điểm, bí danh
   phiên bản và kết quả. Vô hiệu hóa khóa cũ tại Google rồi kiểm lại trước khi xóa. Chỉ tắt
   phiên bản trong kho không thu hồi khóa tại Google. Nếu thất bại, giữ cờ tắt, khôi phục
   phiên bản đã kiểm còn an toàn và còn hiệu lực. Khi nghi lộ, ngắt Google và thu hồi
   bản lộ ngay, không khôi phục bản đó. Đổi client hoặc callback cần kiểm lại ma trận và
   recreate Identity. Không xóa dữ liệu tài khoản hay hạ schema để tắt Google.

#### Quyết định phát hành và diễn tập phục hồi (#1247)

**Mặc định NO-GO.** Ghi một biên bản cho đúng môi trường và cặp bản phát hành. Chủ dự án
xác nhận ai quyết định mở hoặc dừng, ai trực App và cơ sở dữ liệu, ai có quyền xoay và thu
hồi khóa ở Google, ai phụ trách sự cố dữ liệu và cách liên hệ. Ghi người thực tế và ca trực
trong hồ sơ riêng. Thiếu phân công, quyền, bằng chứng hoặc kết quả còn mâu thuẫn thì giữ tắt.
Chỉ kích hoạt khi đã có cả quyết định GO và quyền thực hiện riêng.

| Điều kiện | Bằng chứng phải đọc lại trước khi mở |
| --- | --- |
| [#1238](https://github.com/loveoverflowcom/vink/issues/1238) và [#1239](https://github.com/loveoverflowcom/vink/issues/1239) | Nội dung pháp lý được duyệt, URL công khai trên miền đã xác minh, liên kết từ consent, ma trận môi trường và quyền ở trên đều khớp. |
| [#1245](https://github.com/loveoverflowcom/vink/issues/1245) | Trên host đích, kiểm mount và quyền, ACL hai proxy, chặn đi thẳng và đường dự phòng khi ngắt riêng Google. |
| [#1246](https://github.com/loveoverflowcom/vink/issues/1246) | Đủ [ma trận mục 7](google-sign-in.md#kiểm-thử-tối-thiểu), thử thật trên HTTPS staging cùng bản, review bảo mật độc lập, kiểm chênh lệch thời gian, log đã che và cache từ edge đến Identity. |
| [#1247](https://github.com/loveoverflowcom/vink/issues/1247) | Biên bản nâng cấp, khôi phục, tắt cờ và xoay khóa dưới đây. Đối chiếu lại mọi bằng chứng bị ảnh hưởng khi đổi SHA, image, cấu hình hoặc dữ liệu. |

**Trước khi đổi schema, kể cả khi Google tắt**

1. Ghim SHA nguồn và đích, digest từng image, phiên bản PostgreSQL, bộ Compose, ledger
   từng owner và kết quả đọc/ghi ban đầu. Cây chưa có overlay Google không dùng được bộ
   bốn. Khi đó nâng cấp trong cấu hình tương thích đã kiểm trên cả hai cây, giữ Google tắt.
   Chỉ thêm overlay ở lượt riêng khi đã có đường quay lại tương thích.
2. Chạy `cargo xtask verify postgres lifecycle` trên cluster thử riêng. Diễn tập thêm với
   hai bộ binary và dữ liệu giả có cả phiên Product, Staff, mật khẩu, mã và thư. Ghi số dòng,
   thời gian chờ và giữ khóa trên `email_challenges` và `mail_deliveries` bằng `pg_locks`,
   khoảng lấy mẫu và thời gian cả lệnh. Thử có giao dịch giữ khóa, kiểm lỗi không làm
   đổi dữ liệu hay ledger. Dừng nếu vượt cửa sổ đã duyệt hoặc không xác định được bên giữ khóa.
3. Dùng **cùng DB đã nâng cấp** để thử readiness riêng từng binary, ghi `old_on_result`
   và `new_on_result` cho từng owner. So version và SHA-384 từng migration với binary
   tương ứng. Nếu bản cũ trả `503 diverged` do migration mới, ghi `FAIL` và loại rolling.
   Lỗi khác hoặc checksum lệch cần điều tra. Bản mới phải đạt
   `new_on_result=PASS` trên schema đích. Trên bản phục hồi từ backup trước nâng cấp,
   yêu cầu `old_on_restored=PASS`. Kiểm Worker với ledger App.
4. Theo [cửa sổ bảo trì](../../../infra/production/cloudflare-edge.md#nâng-cấp-trong-cửa-sổ-bảo-trì)
   với `--maintenance --schema-review <tệp>`, đúng cặp image và bộ backup đã xác minh trong
   24 giờ. Chặn khởi động lại, ngừng ghi, drain App, Worker, Identity **gồm worker gửi thư**
   và Notifications nếu có. Đợi thoát mã 0, đối soát thư đang gửi và lease, kiểm
   `pg_stat_activity` hết kết nối từng DB trước khi dump và giữ bản sao sau drain.
   Không tự gửi lại thư khi chưa rõ kết quả.
5. [Khôi phục thử từng owner](../../../infra/production/README.md) vào DB riêng với đúng role.
   Kiểm SHA256SUMS, chạy `pg_restore --exit-on-error`, ghi thời gian và so số dòng, hash,
   ràng buộc, phiên, liên kết, dấu gỡ và ledger. Thực hiện hàng rào recovery của App, đối soát
   Notifications và thu hồi phiên Staff theo §9 trước khi mở lại Staff. Giữ dump, journal
   và bản sao có kiểm soát truy cập đến khi người phụ trách cho phép dọn.
6. Khi origin đóng, kiểm từng provider rồi App với Google tắt, Worker vẫn dừng. Chỉ mở ghi
   khi probe riêng và ledger đều đạt. Trước `origin_opening` dùng `rollback-origin` nếu
   journal cho phép. Từ pha này, kể cả khi mất phản hồi, coi như có ghi mới. Giữ nguyên
   dữ liệu, đối chiếu journal, khôi phục theo chiều tiến. Không tráo bản sao cũ vào DB đang chạy.

**Dừng và hậu kiểm.** Ghi mốc UTC, SHA, phiên bản cấu hình, số lượt và độ trễ theo nhóm
trước và sau thay đổi. Khi sai tài khoản, cấp sai quyền, phát lại thành công, lộ dữ liệu,
cache callback, sai miền hoặc mất đường đăng nhập cũ, ngắt Google ngay theo mục **Ngắt và hủy**
và báo người trực. So lỗi đổi mã, JWKS, `429`, `503` và hàng đợi thư (§5) với mức nền
và giới hạn đã duyệt cho ca trực. Dừng nếu vượt giới hạn hoặc mất khả năng theo dõi.

- Sau khi tắt, kiểm mọi App, hủy cả lượt trước callback lẫn lượt chờ OTP. Thử lại mã đúng
  của lượt đã hủy trên môi trường cô lập sau khi mở lại. Không được cấp phiên. Đối chiếu
  liên kết, phiên đã giao, đăng xuất và phát lại cookie cũ. Kiểm mật khẩu và OTP, kể cả
  OTP vào **đúng subject** vừa tạo bằng Google chưa có mật khẩu. So tại nguồn, chỉ ghi
  kết quả khớp. Mất cả Google và hộp thư vẫn [chưa có quyết định](google-sign-in.md#9-điểm-còn-mở).
- Khi được phép mở hoặc phục hồi, kiểm lại health, phiên, cờ, proxy và cache trên từng
  instance. Với quyền thử Google thật, dùng lượt mới kiểm callback, hồ sơ và logout.
  Ghi kết quả từng bước, sự cố, quyết định giữ tắt hay tiếp tục và người nhận bàn giao.
  Không đính kèm dump, log thô hoặc dữ liệu nhận diện.

## 4. Kiểm chứng gửi thật (trước khi bật)

1. Chủ dự án tự chạy `vink-identity mail test <hộp-thư-thử>` đến hộp thư do mình kiểm soát.
   Dùng cùng transport với worker, không có mã và không cần DB. Ghi riêng provider accepted
   và mailbox delivered (xác nhận trong hộp thư).
2. Sau khi mở trên test, xin mã thật và xác minh trên trình duyệt ban đầu. Kiểm `From`,
   tiêu đề tiếng Việt, mã, session/bút danh và thư có vào spam không.
3. `vink-identity mail status` phải về `pending 0`; log chỉ có delivery ID, loại và mã số lỗi.
   Không đưa key, mã đăng nhập, địa chỉ hay nội dung provider vào bằng chứng. Mock HTTP không
   thay thế phép kiểm thật; phép gửi thật do chủ dự án thực hiện.

## 5. Giám sát

| Tín hiệu | Nguồn | Ngưỡng gợi ý |
| --- | --- | --- |
| `mail_queue.pending`, `oldest_pending_seconds` | `/health/ready` của Identity, `vink-identity mail status` | Thư chờ > 60 s: relay chậm/sập |
| `mail_queue.failed_last_hour` | như trên | > 0 liên tục: domain/credential/relay |
| `code delivery failed; retrying` (`failure`, `status`) | log Identity | Nhiều `connect`/`tls`: egress/DNS; `429`/HTTP `5xx`: provider giới hạn/lỗi |
| `sign-in code refused: throttle` (`throttle=global`) | log Identity | Có thể bị flood: xem §6.2 |
| `sign-in request refused: network ceiling` | log App | Một mạng thử liên tục |
| `write refused at commit: principal suspended` | log App | Đình chỉ đang chặn ghi (mong đợi) |

Readiness Identity báo `mail_transport` và `production_authentication` (`not_accepted` với Resend API,
`not_implemented` với outbox cục bộ) cho tới khi D-05 Accepted. Backlog thư **không** làm readiness
`503`: xác minh phiên không phụ thuộc mail.

## 6. Sự cố

### 6.1 Resend không nhận thư
Không cần can thiệp ngay: API vẫn `202`, thư được giữ và thử lại tối đa 5 lần trong hạn mã;
mã sống 10 phút. Sau đó thư `failed`, người dùng xin mã mới (tối đa 3 mã/15 phút/địa chỉ). Nếu sự
cố kéo dài, cân nhắc tạm `VINK_AUTH_SIGN_IN=disabled` để người dùng thấy thông báo rõ thay vì chờ thư.

### 6.2 Flood xin mã
Trần toàn cục chặn mọi mã mới khi vượt (suy giảm có chủ ý, bảo vệ chi phí/uy tín domain). Hạ
`VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT` nếu cần, chặn ở edge/WAF (giới hạn băng thông/kết nối là
việc của edge; App không chống DDoS thể tích), kiểm `VINK_TRUSTED_PROXIES` đúng.

### 6.3 Tài khoản bị lạm dụng hoặc chiếm
1. `vink-app principal suspend <principal> <lý do>` — có hiệu lực **ngay tại commit** cho mọi lệnh
   ghi được bảo vệ và ở request kế tiếp cho đọc riêng tư.
2. `vink-identity account disable <subject>` — thu hồi mọi phiên trong cùng transaction.
Thứ tự này quan trọng: disable ở Identity không fence được request App **đang chạy** (hai database,
không có giao dịch xuyên owner); đình chỉ ở App thì có.

Nếu chỉ tài khoản Google bị chiếm: `vink-identity account unlink google <subject> <sub của Google>` gỡ đúng cặp,
đóng lượt đăng nhập Google đang dở và thu hồi mọi phiên Product, giữ phiên Staff. Sai cặp thì thoát `2` và không đổi gì.
Chỉ người có quyền trên Identity sau khi xác minh yêu cầu và cặp định danh mới được chạy.
Dùng phiên quản trị cô lập, không ghi history hoặc trace. Tham số có thể lộ qua danh sách
tiến trình và đầu ra có UUID. Không chép lệnh đã điền hay kết quả thô vào biên bản.
Kiểm dấu ở `external_identity_unlinks`, phiên Product cũ bị từ chối, quyền Staff không đổi
và đường OTP về đúng subject. Nếu mất cả hộp thư, chuyển cho chủ sản phẩm.

### 6.4 Lộ API key mail
Cấp key chỉ quyền gửi cho cùng domain/môi trường. Ghi file riêng `0600` đúng owner rồi
thay atomically trong thư mục secret mount; worker đọc lại ở lần gửi kế tiếp. Nếu mount một
file thay vì thư mục, recreate container để thấy inode mới. Smoke bằng hộp thư được phép, rồi
thu hồi key cũ (nếu đang bị lạm dụng, thu hồi trước). Không đưa key vào issue, log, ảnh, Git
hay shell history.

### 6.5 Lộ DB Identity
DB chỉ có hash phiên/mã; mã đang chờ gửi lưu rõ trong `mail_deliveries.code` tới khi gửi xong
(không đủ để trả lời challenge vì thiếu bí mật client). Thu hồi toàn bộ phiên bằng
`UPDATE sessions SET revoked_at = now(), revoked_reason = 'logout' WHERE revoked_at IS NULL` (role
migrator/DBA) nếu nghi ngờ hash bị dùng sai.

## 7. Xoay secret

| Secret | Cách xoay | Ảnh hưởng |
| --- | --- | --- |
| API key Resend | §6.4 | Không |
| OAuth client secret Google | [§3.2](#32-google-cho-product-web) | Identity đọc lại tệp mỗi lần đổi code |
| Mật khẩu role PostgreSQL | Đổi ở PostgreSQL → cập nhật URL → restart tiến trình | Gián đoạn ngắn; phiên giữ nguyên |
| Phiên | Không có khóa ký (phiên opaque, chỉ lưu hash): không cần xoay; thu hồi theo §6.3/§6.5 | — |

## 8. Retention

| Dữ liệu | Giữ | Xóa bởi |
| --- | --- | --- |
| Challenge + thư | 7 ngày sau hết hạn; mã xóa ngay khi thư tới trạng thái cuối | Identity `serve` (mỗi giờ), `vink-identity maintenance prune` |
| Phiên | 30 ngày sau khi đóng (hết hạn/thu hồi) | như trên |
| Lượt đăng nhập Google | 1 ngày sau hết hạn; nonce, verifier và proof xóa ở lần `prune` đầu tiên sau hết hạn | như trên |
| Dấu gỡ liên kết Google (hash của `sub`) | Không xóa tự động; 1 ngày nếu tài khoản đã xóa | như trên |
| Bộ đếm rate limit (khóa giả danh hóa) | 1 ngày sau cửa sổ | `vink-worker` (mỗi giờ), `vink-app maintenance prune` |
| Tài khoản, địa chỉ đã xác minh, principal, binding | Không xóa tự động | — |

## 9. Rollback

**Riêng Google**, làm theo [§3.2](#32-google-cho-product-web) để giữ mật khẩu, mã email
và phiên đã giao. Chỉ quay về binary đã chứng minh tương thích với schema hiện tại.
Nếu binary trước Google báo `diverged`, giữ bản tương thích và tắt cờ trong khi xử lý.

[Hạ schema Google](../../../services/vink-identity/migrations-rollback/20261222000000_google_sign_in.down.sql)
là thao tác mất dữ liệu cần quyền riêng. Chỉ diễn tập trên bản sao cô lập sau drain và backup.
Dùng role migration Identity trong một transaction. Kiểm rollback transaction giữ nguyên
hash trước khi thử commit trên bản sao. Khi commit sẽ mất liên kết, lượt OAuth, proof,
dấu gỡ, challenge và thư Google. Kiểm tài khoản, email, mật khẩu, phiên và thư khác
vẫn nguyên vẹn. Thử OTP với đúng subject Google cũ. Nâng lại không tái tạo liên kết,
cần xác nhận theo quy tắc 3. Khi phục hồi từ dump, đối soát mọi lần gỡ, thu hồi, khóa
và xóa xảy ra sau mốc dump trước khi phục vụ để tránh mở lại quyền đã mất.

**Khi cần dừng đăng nhập chung**, tắt gate riêng của môi trường và recreate App, giữ Identity phục vụ phiên cũ. Kiểm giao diện đăng nhập
đã đóng, route tạo phiên trả `501`, phiên hợp lệ vẫn xác minh/đăng xuất và dữ liệu không đổi.
Gate chỉ chặn tạo phiên mới; thư đã xếp hàng hoặc hành động từ phiên đang mở không tự dừng.
Nếu cần dừng mọi lần gửi, ngắt egress của proxy Resend riêng theo
[hướng dẫn production](../../../infra/production/README.md), không tắt Identity hay PostgreSQL.

Không downgrade schema để rollback cấu hình. Khi rollback binary sau migration, sao lưu theo
[owner](../../../services/postgres/README.md) và chỉ dùng down migration tương ứng đúng version
sau khi đối chiếu guard lịch sử. Với migration Resend, đóng cổng tạo phiên và ngừng nhận intent
mail mới; đợi delivery hiện có xử lý xong hoặc hết hạn, dừng các worker Identity và dùng
[down migration Resend](../../../services/vink-identity/migrations-rollback/20261120000000_resend_payload_fence.down.sql).
Không chạy lẫn worker SMTP cũ và worker Resend mới: worker cũ không hiểu ràng buộc payload,
có thể gửi trùng; không rollback cả outbox hay chỉnh tài khoản chỉ để tắt auth.

Phiên Staff (#744) có trình tự riêng. Tắt phát hành trên mọi App bằng
`VINK_STAFF_SIGN_IN=disabled` hoặc bỏ cả hai biến Staff. Khi các request đăng nhập đang chạy đã
kết thúc, chạy `vink-identity sessions revoke staff`. Rollback binary dùng
[down migration purpose](../../../services/vink-identity/migrations-rollback/20261210000000_session_purpose.down.sql)
sau bước đó. Sau khi khôi phục Identity từ bản sao lưu, thu hồi phiên Staff trước khi mở lại cửa
Staff. Xem [Phiên Product và Staff §5–§6](staff-session.md#5-nâng-cấp-dừng-phát-hành-rollback).

## Cutover email bắt buộc (#607)

Thực hiện riêng trên từng bộ Identity, App và Notifications của cùng môi trường. Đối chiếu định danh cluster, DB và role qua inventory triển khai. Ghi số đếm và checkpoint vào evidence riêng tư. [Vòng đời xóa](account-deletion.md) quy định các dấu vết cần bảo toàn.

1. Đóng intake Auth và mọi writer Identity cũ, đợi transaction đang xử lý kết thúc. Chụp bộ backup nhất quán và ghi mốc receipt để có thể khôi phục đồng bộ. Giữ App reconciler, Identity RPC đọc receipt và relay sẵn sàng trên đúng bộ DB. Dùng CLI bản mới trên schema Identity có migration xóa tài khoản #550.
2. Chạy `vink-identity maintenance verified-email inventory` với cấu hình Identity của bộ này. Kết quả gồm số account chưa retired đã xét và số vi phạm. Schema nguồn có primary key theo account, UNIQUE address và NOT NULL cho address/verified_at. Nếu schema thực tế lệch lịch sử migration, dừng để đối soát trước khi phân loại.
3. Đối chiếu preflight với inventory của đúng bộ DB rồi chạy `vink-identity maintenance verified-email retire`. Mỗi batch lấy khóa và kiểm lại mailbox bằng parser Identity. Giao dịch sử dụng cùng owner retirement và outbox của DEL-01..08. Nếu bị gián đoạn, chạy lại. Receipt đã commit giữ operation ban đầu và được App xử lý tiếp. Nếu ràng buộc PK, UNIQUE hoặc NOT NULL của schema cũ bị thay đổi ngoài migration, lệnh dừng trước khi thu hồi. Đối soát schema và ownership trước lần chạy tiếp theo.
4. Inventory lại phải trả `invalid=0`. Trong Identity đợi `SELECT count(*) FROM account_deletions WHERE applied_at IS NULL` về 0. Đối chiếu receipt theo account, operation và accepted_at với App cùng bộ. Kiểm checkpoint purged và trạng thái relay theo [quy trình deletion](account-deletion.md). Giữ binding, tombstone và bằng chứng kiểm duyệt.
5. Chạy migration Identity bằng role migration. Khóa và ràng buộc cuối cùng từ chối mở schema mới khi vẫn có subject thiếu hoặc sai mailbox. Kiểm zero vi phạm, đăng ký, OTP, đăng nhập và đọc email riêng tư bằng binary mới trước khi mở lại intake. Recovery sau lỗi cần giữ mọi receipt mới hơn backup. Giữ cổng đóng nếu không thể xác minh đã replay đủ receipt ở cả hai DB.

Khôi phục mật khẩu là luồng riêng của #181 và còn chờ quyết định về phiên sau reset.

## TOTP và mã dự phòng ở Identity (#1467)

Chưa mở cho người dùng. Giữ cờ mở thiết lập ở App tắt. Chỉ xem xét mở sau khi có App hiểu kết quả mới
(#1468), giao diện và đường khôi phục khi mất cả hai đã được diễn tập (#1470). Không dùng việc tháo khóa
để đóng thiết lập. Tài khoản đã bật phải tiếp tục qua bước hai.

1. Kiểm tra đồng hồ máy chủ, sao lưu cơ sở dữ liệu và lưu khóa ở nơi tách biệt, giới hạn quyền truy cập.
   Xác minh có thể khôi phục cả hai. Cập nhật App đọc được [RPC](../../../services/vink-identity/contracts/rpc/v1/README.md)
   trước khi cho phép tài khoản đầu tiên bật. Dùng migration Identity `20261231000000_second_factor.sql`
   với PostgreSQL READ COMMITTED. Không tài khoản nào tự bật. Cập nhật cả Identity và tiến trình gửi thư.
2. Đặt `VINK_IDENTITY_TOTP_KEYS_FILE` tới tệp thường riêng của UID chạy Identity, mode `0600`, tối đa 16 KiB,
   không dùng symlink. Mỗi dòng là số phiên bản nguyên dương, dấu hai chấm và Base64 chuẩn của 32 byte
   ngẫu nhiên mới. Không lặp số phiên bản. Không ghi khóa, mã, handle hay URI `otpauth` vào lệnh, nhật ký hoặc ticket.
3. Khi xoay, giữ mọi dòng cũ, thêm phiên bản cao hơn, thay tệp nguyên tử và khởi động lại đồng bộ các tiến trình
   đọc khóa trước khi nhận yêu cầu. Bản cao nhất dùng cho lần ghi mới. Khóa cũ không tự mã hóa lại. Đếm theo
   `key_version` trong `account_totp` và `totp_setups`, giữ khóa giải mã cho cả các bản sao lưu còn hiệu lực.
   Nếu gặp 503, kiểm quyền, phiên bản và khôi phục nội dung khóa từ bản sao bảo mật. Không xóa bản ghi TOTP.
4. Theo dõi số dòng `security_notices` có `finished_at IS NULL` và số dòng có `delivered IS FALSE`.
   Kiểm tra worker, kết nối mail và hạn thuê trước khi can thiệp. Worker lấy lại thư hết hạn thuê với cùng
   định danh. Mỗi sự kiện có một dòng trong giao dịch, nhà cung cấp có thể nhận lại khi worker chết sau gửi.
   Sự kiện dùng mã dự phòng và sự kiện quản lý đi cùng nhau có hai thư riêng.

**Lùi phiên bản.** Dừng thiết lập mới. Giữ schema mới và khóa, có thể chạy Identity bản trước #1467
khi cần. Trigger chặn cấp phiên và xóa tài khoản đã bật. Dùng lại bản mới để phục hồi dịch vụ cho họ.
Muốn lùi schema, dừng luồng ghi, để worker mới xử lý hết thư rồi dừng worker. Kiểm tra không còn bất kỳ
dòng nào ở `account_totp` và không còn thư chờ. Chạy bằng `psql -v ON_ERROR_STOP=1 -f` với
[script lùi](../../../services/vink-identity/migrations-rollback/20261231000000_second_factor.down.sql)
trên đúng cơ sở dữ liệu Identity. Script khóa bảng và dừng khi còn tài khoản đã bật hoặc thư chờ.
Không ép xóa dữ liệu để qua chốt. Khi lùi thành công, thiết lập dang dở, lịch sử phương thức và thư
đã xử lý bị loại bỏ, phiên từng bị thu hồi vẫn bị thu hồi. Chạy lại kiểm tra đăng nhập trên tài khoản thử.

### Chuyển phiên bản App, kiểm đồng hồ và phục hồi (#1468)

1. Giữ `VINK_AUTH_TWO_FACTOR=disabled` (mặc định) trên mọi App. Cập nhật App trước.
   Identity cũ vẫn nhận đăng nhập và quản trị như cũ, API hai bước trả 404. Chạy migration
   Identity như trên, rồi cập nhật Identity và worker với đủ khóa. Thử tài khoản đối chứng
   ở cả Product và Staff, xác nhận log không có bí mật. Khi đã có giao diện và #1470 được
   nghiệm thu, chỉ mở bằng `enabled` trên toàn bộ App theo phê duyệt vận hành riêng.
2. Nếu mã bị từ chối hàng loạt, so UTC của App, Identity, PostgreSQL và bộ đồng bộ thời gian.
   Kiểm NTP, giờ tự động trên thiết bị, đúng khóa và đúng tài khoản. Mã có 6 chữ số, chu kỳ 30 giây,
   lệch tối đa một chu kỳ mỗi phía. Sau khi sửa giờ, chờ mã mới hơn mốc đã dùng. Không nới cửa sổ
   hoặc đặt lùi bộ đếm. Có thể dùng một mã dự phòng thay mã ứng dụng.
3. Đóng hai POST thiết lập bằng `disabled` và đợi yêu cầu đang chạy kết thúc. Kiểm tra tài khoản
   đã bật vẫn bị yêu cầu bước hai, xem được trạng thái, tạo mã mới và tắt được. Nếu cần lùi,
   ưu tiên giữ App và Identity hiểu bước hai. Khi buộc phải lùi binary, đóng cửa nhận yêu cầu,
   lùi Identity theo chốt bên trên, chỉ lùi schema khi đủ điều kiện, lùi App cuối cùng.
   App cũ gặp tài khoản đã bật sẽ không cấp phiên. Khôi phục phiên bản mới kèm khóa để phục vụ lại.
4. Sau sự cố, giữ kín lưu lượng và dừng writer. Phục hồi bộ DB đồng nhất và đúng các phiên bản
   khóa vào vùng cách ly. Đối chiếu mốc WAL, receipt xóa tài khoản, khóa và thế hệ TOTP,
   bộ đếm cao nhất đã chấp nhận, thay đổi mật khẩu, bộ mã và thu hồi phiên. Phát lại tới mốc
   an toàn từ nguồn đã xác minh. Thu hồi phiên cũ và vô hiệu hóa lượt chờ, thiết lập dở và mã
   email còn hiệu lực trước khi mở lại.
5. **Mã dự phòng đã dùng sau thời điểm sao lưu có thể sống lại.** Nếu thiếu lịch sử dùng mã,
   đánh dấu đã dùng toàn bộ mã còn lại của các bộ bị ảnh hưởng khi vẫn cách ly. Kiểm tra số mã
   còn hiệu lực bằng 0 và mã cũ bị từ chối. Yêu cầu thành viên có ứng dụng tạo bộ mới sau khi
   chứng minh cả hai bước. Không gỡ TOTP để khắc phục. Nếu chưa đối soát được thế hệ khóa,
   quyền, trạng thái xóa hoặc bộ đếm, tiếp tục cách ly tài khoản liên quan cho đến khi xác minh
   xong. Mất cả hai dùng quy trình riêng của #1470 khi đủ điều kiện.

[Diễn tập scratch](../../engineering/scoped-workflows.md) dùng `VINK_TWO_FACTOR_DRILL=1`
để thử cả hai tổ hợp binary, thiếu khóa, xoay khóa, lùi bị chặn, lùi ngoại tuyến, nâng lại
và phục hồi `pg_dump` sang DB tạm thứ hai. Ghi SHA nguồn và SHA-256 của binary, phiên bản
PostgreSQL, kết quả, số lượng trước và sau, tuyệt đối không đính kèm dump, khóa hay cookie.

## Khôi phục xác thực hai bước

Áp dụng [ACC-09](README.md#acc-09). **Chưa mở TOTP trên production.** Trang xác nhận hủy
chưa có giao diện. Đợi duyệt giao diện, nghiệm thu đủ luồng và quyết định vận hành riêng.
Không bật thiết lập để thử việc khôi phục trên hệ thống thật.

### Thành viên và ghế Admin

- **CHOICE-01 của #1470** kết hợp A và B. App dùng cookie lượt chờ Product để hỏi Identity về chủ thể. Với yêu cầu gửi mã, mở yêu cầu
  hoặc hoàn tất, App lấy khóa SHARE trên bảng ghế rồi đọc binding và ghế trong câu lệnh tiếp
  theo. Khóa vẫn bảo vệ khi chưa có dòng ghế. Dừng nếu chờ khóa quá một giây, không đọc được
  ghế hoặc có ghế. RPC ghi có hạn 4,5 giây. Trong lúc đó các yêu cầu khôi phục khác vẫn
  đọc được ghế, còn lệnh cấp hoặc thu ghế cho cả những tài khoản khác có thể phải đợi.
  Người bị đình chỉ vẫn tự khôi phục được. Quyền App giữ nguyên.
- Cả Staff và lệnh `vink-app admin add` giữ khóa ghi ghế và gọi Identity để đóng yêu cầu,
  vô hiệu mã email đang chờ trước khi chốt. Cấu hình đúng `VINK_IDENTITY_SOCKET` và
  `VINK_IDENTITY_SERVER_UID` cho cả CLI. Trục trặc RPC thì không cấp ghế. Có thể cần mở
  lại yêu cầu nếu Identity đã hủy nhưng giao dịch cấp ghế sau đó thất bại. Không thêm ghế
  trực tiếp bằng SQL. Khi quá hạn RPC, đọc lại trạng thái trước khi thử lại.
- **CHOICE-02 của #1470** chọn A vì hàng đợi đã có chỉ mục theo giờ gửi, cơ chế thuê
  và thử lại. Không cần tác vụ quét thêm. Identity khóa tài khoản, đối chiếu lượt chờ, thế hệ email, mật khẩu, TOTP và giờ PostgreSQL.
  Tạo thư báo cùng thư hẹn sau 144 giờ trong một giao dịch. Khi giao thư, worker khóa dòng
  thư và kiểm lại hạn thuê. Nếu yêu cầu còn mở, worker đối chiếu khóa hủy với giá trị
  băm của yêu cầu trước khi gửi. Sai khóa thì giữ thư để thử lại sau khi khôi phục
  đúng bộ khóa. Hủy trước hoặc đã đủ 168 giờ thì không gửi lời nhắc sắp hết thời gian
  chờ nữa. Thư báo ban đầu vẫn được gửi.
  Cửa sổ gửi lại 23 giờ tính từ lần nhận việc đầu tiên, kể cả thư hẹn sau sáu ngày. Nếu nhà cung cấp đã nhận
  thư, thư có thể đến sau lúc hủy, nhưng khóa hủy hết hiệu lực. Worker khởi động lại dùng
  cùng mã thư. Giữ nguyên khóa theo phiên bản đến khi mọi yêu cầu và thư liên quan đã đóng.
- Chỉ lấy origin từ cấu hình Product. Kiểm đúng `VINK_PUBLIC_ORIGIN` và HTTPS. Dùng đường
  `/account/two-factor/recovery` với khóa sau dấu `#`. Trang tương lai cần xóa fragment
  khỏi lịch sử ngay khi đọc, tránh analytics, chỉ gửi khóa trong body khi người dùng xác nhận.
  Tuyệt đối không ghi khóa, cookie, mã email, địa chỉ hoặc nội dung thư vào log hay phiếu hỗ trợ.

### Gỡ cho người đang giữ ghế, kể cả Admin duy nhất

1. Chỉ người vận hành được giao quyền truy cập máy chủ Identity và quyền xử lý sự cố tài khoản
   mới chạy lệnh. Dùng phiên cá nhân có ghi nhận người thực hiện. Ghi mã sự cố, người phê duyệt,
   thời điểm và căn cứ xác minh trong sổ vận hành hạn chế truy cập. Không dùng quy trình này
   cho thành viên. CLI của Identity không thể tự xác định ai giữ ghế.
2. Liên lạc lại bằng kênh đã lưu từ trước sự cố, ví dụ gọi số đã đăng ký và đối chiếu trực tiếp
   hoặc qua video với người phụ trách đã biết chủ thể. Đối chiếu với hồ sơ phân quyền ban đầu.
   Không dựa riêng vào hộp thư, ảnh chụp, thông tin liên hệ mới cung cấp hay phiên đang mở.
   Nếu mâu thuẫn, nghi bị chiếm hoặc thiếu bằng chứng, dừng và chuyển người phụ trách an toàn.
3. Đối chiếu `vink-app admin list` với binding hiện hành trong App. Người có quyền đọc dùng
   câu lệnh tham số hóa sau trong phiên riêng, không lưu kết quả vào log. Yêu cầu đúng một dòng.

   ```sql
   SELECT b.subject_id FROM principal_bindings b
     JOIN moderation_admin_seats s USING (principal_id)
    WHERE b.authority = 'vink-identity' AND b.principal_id = $1;
   ```

   Xác nhận lại UUID **subject Identity** với hồ sơ đã kiểm. Không dùng UUID principal thay thế.
   Khi đây là Admin duy nhất, giữ nguyên ghế, yêu cầu người phụ trách vận hành được ủy quyền
   kiểm chứng độc lập ngoài hệ thống. Không tự phê duyệt, không tạo Admin tạm và không chuyển
   sang khôi phục qua email. Nếu không thể xác minh, giữ nguyên TOTP và chuyển cấp sự cố.
4. Kiểm máy, bản phát hành, đúng DB Identity và quyền runtime như lệnh `account disable`.
   Chỉ dùng mã sự cố làm lý do, 1–100 ký tự trên một dòng. Không để thông tin cá nhân trong argv.

   ```sh
   vink-identity account remove-two-factor "$subject_uuid" --reason "$incident_id"
   ```

   Đọc mã audit và số phiên bị thu hồi. Đối chiếu `factor_removal_audit`, UID hệ điều hành
   và sổ vận hành. Sai ID hoặc thiếu lý do thì dừng. Nếu gián đoạn, kiểm audit và trạng thái
   trước khi lặp. Chạy lại khi đã tắt không sinh thêm audit hoặc thư.
5. Kiểm thư `operator_removed` đã giao, phiên Product và Staff đã thu hồi, bộ mã và lượt chờ
   đã xóa. Liên hệ lại qua kênh tin cậy. Chủ tài khoản kiểm soát hộp thư, đổi mật khẩu nếu
   nghi lộ, đăng nhập lại, thiết lập khóa mới và cất mã dự phòng mới khi được phép.
   Kiểm đăng nhập Staff và rà soát thay đổi ghế, quyền, liên kết lạ trước khi kết thúc.

### Nâng, lùi và diễn tập

Dừng ghi và worker cũ, sao lưu hai DB, kiểm bộ khóa và chạy migration Identity
`20261231010000` trước khi nhận lưu lượng mới. Cập nhật cả App, CLI, Identity và worker.
Không chạy lẫn các bản cấp ghế cũ khi có yêu cầu khôi phục. Bản #1468 vẫn đòi bước hai
nhưng không xử lý được việc khôi phục. Dừng lưu lượng mới trước khi lùi binary.
Đợi thư thông báo tức thời xử lý xong rồi dừng worker. Chạy
[script lùi #1470](../../../services/vink-identity/migrations-rollback/20261231010000_factor_recovery.down.sql)
bằng `psql -X -v ON_ERROR_STOP=1 -f` với quyền migration trước mọi script lùi cũ hơn.
Script đóng mọi yêu cầu đang chờ, bỏ các mã email và thư riêng của luồng này, giữ audit,
TOTP, mã dự phòng và phiên. Khi phục hồi snapshot cũ, cách ly lưu lượng và worker,
đối chiếu cả lịch sử thay đổi ghế và khóa. Hủy các yêu cầu và bằng chứng chờ trên bản
phục hồi trước khi mở lại để không khôi phục yêu cầu đã bị hủy ngoài snapshot.

Trên máy thử, dùng [hướng dẫn scratch](../../engineering/scoped-workflows.md) và
`VINK_RECOVERY_DRILL=1`. Kịch bản tạo chủ thể thử và một ghế, đối chiếu binding, thử
sai ID, thiếu lý do, chạy lệnh đúng rồi lặp, kiểm audit, thư, phiên và lần đăng nhập mới.
Ghi SHA, kết quả từng chốt và số liệu tổng hợp vào PR. Việc xác minh con người phải được
diễn tập ngoài hệ thống, không dùng dữ liệu người thật trong kịch bản.
