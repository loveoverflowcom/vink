# Vink Identity

Tiến trình riêng sở hữu **authentication facts** và trạng thái credential/bảo mật. Mặc định chưa
có authority (`authority_not_configured`). Authority native hỗ trợ mã email và email/mật khẩu
(tên đăng nhập cũ còn được nhận tới [#1360](https://github.com/loveoverflowcom/vink/issues/1360))
qua cùng tài khoản và phiên opaque ([ADR D-05, Provisional](../../docs/domains/accounts/authentication-authority.md)).
Identity lưu địa chỉ đã xác minh, challenge, hash mật khẩu và outbox trong `vink_identity`. Mã được gửi bởi worker của
`serve` qua Resend HTTPS API hoặc outbox cục bộ khi phát triển. Đường
mail production đã có code và bằng chứng giao thức, nhưng D-05 vẫn **Provisional** (readiness báo
`production_authentication: not_accepted` với Resend API, `not_implemented` với outbox cục bộ); vận hành
xem [runbook](../../docs/domains/accounts/authentication-operations.md). Ranh giới database/process:
[ranh giới PostgreSQL và Identity](../../docs/architecture/identity-database-boundaries.md).

| Thuộc Identity | Thuộc App (`vink-app`) |
| --- | --- |
| Tài khoản (subject), địa chỉ email đã xác minh, challenge mã một lần, phiên (chỉ lưu hash); xác minh credential, trả fact `subject` + thời điểm | Principal Vink ổn định, binding `(authority, subject)` → principal, đình chỉ, carrier cookie/Bearer |
| Disable tài khoản (lệnh vận hành), thu hồi phiên khi logout/disable/đổi email | Quyền admin/biên tập/kiểm duyệt/xuất bản, tác phẩm, nháp, publication trong `vink` |

Identity không cấp quyền nghiệp vụ, không đọc bảng App; App không đọc bảng Identity. Hai crate
không import nhau (`verify quick` kiểm manifest và SQL); không dùng chung password database,
session hay cookie với Cantos/VOT.

| File | Vai trò |
| --- | --- |
| [src/main.rs](src/main.rs) | `vink-identity [serve\|migrate\|account …\|maintenance prune\|mail status]`; socket, worker, prune hằng giờ, shutdown, mã thoát 0/1/2 |
| [src/config.rs](src/config.rs) | Cấu hình, kiểm hợp lệ, che URL |
| [src/http.rs](src/http.rs) | Health, contract v1, xác thực caller theo peer uid, deadline; parse request, gọi một use case, ánh xạ kết quả sang wire |
| [src/contract.rs](src/contract.rs) | Kiểu wire canonical; lỗi có message cố định; không gắn với SQL |
| [src/authority.rs](src/authority.rs) | Use case của authority: chặn theo phương thức (`Method`), điều phối, giữ store ở bên trong |
| [src/outcome.rs](src/outcome.rs) | Kết quả use case dùng chung cho store, authority và HTTP, không phụ thuộc SQL hay Axum |
| [src/email_code.rs](src/email_code.rs) | Chính sách thuần: chuẩn hóa địa chỉ, mã 6 số, handle, credential phiên, hash, quyết định một lần thử |
| [src/accounts.rs](src/accounts.rs) | Giao dịch PostgreSQL: challenge và outbox nguyên tử, giới hạn gửi, tài khoản, phiên, đổi email, thêm credential, xóa tài khoản, disable/enable và retention |
| [src/external.rs](src/external.rs), [src/accounts/external.rs](src/accounts/external.rs) | Chính sách thuần và giao dịch của đăng nhập Google: lượt OAuth dùng một lần, liên kết, mã xác nhận, hủy, gỡ liên kết ([đặc tả](../../docs/domains/accounts/google-sign-in.md)) |
| [src/google.rs](src/google.rs) | Client OIDC của Google: URL authorize, đổi code, cache JWKS và kiểm ID token. Endpoint cố định, mặc định tắt |
| [src/identifier.rs](src/identifier.rs) | Email hoặc tên cũ trong một lần kiểm mật khẩu: đúng một giá trị, chuẩn hóa, và khóa đếm khi không có tài khoản |
| [src/password.rs](src/password.rs) | Chuẩn hóa O-12@r5, Argon2id và tương thích hash cũ khi đăng nhập |
| [src/delivery.rs](src/delivery.rs) | Outbox `mail_deliveries`: chính sách retry thuần, claim `SKIP LOCKED` + lease, worker at-least-once |
| [src/mail.rs](src/mail.rs) | Transport: Resend HTTPS API (TLS, API key đọc từ file mỗi lần gửi) và outbox cục bộ (file `0600`, chỉ dev) |
| [src/persistence.rs](src/persistence.rs) | `MIGRATOR` riêng, pool/lifecycle từ `vink-store-postgres` |
| [src/lib.rs](src/lib.rs) | Bảng tầng module; test `levels` đối chiếu đường dẫn trực tiếp `crate::module` trong các tệp đã liệt kê ([physical design](../../.agents/skills/vink-architect/references/physical-design.md)) |
| [migrations/](migrations/) | Schema Identity, gồm `account_passwords` và các challenge có purpose riêng |
| [migrations-rollback/](migrations-rollback/) | Script rollback theo phiên bản. Khôi phục backup theo [quy trình cutover #703](../../docs/domains/accounts/authentication-authority.md#bỏ-thêm-mật-khẩu-sau-đăng-nhập-703) |
| [contracts/rpc/v1](contracts/rpc/v1/README.md) | Contract riêng tư (draft) và fixtures do provider sở hữu |

## Topology và caller

Không có cổng TCP. `serve` nghe HTTP/1.1 trên Unix socket `VINK_IDENTITY_SOCKET`. Thư mục chứa
socket phải tồn tại, không cấp quyền cho other và không cho group ghi (`chmod g-w,o-rwx`); socket
được tạo với mode `0660`. Chỉ socket không ai nghe (`ECONNREFUSED`) mới được thay; socket đang
phục vụ, không xác định được hoặc file thường thì giữ nguyên. Khi dừng, tiến trình chỉ gỡ đúng
file socket nó đã bind (so device/inode), không gỡ socket của instance thay thế.

Mỗi kết nối phải gửi xong request head trong 2 s; mỗi lời gọi contract (kể cả upload body) bị
giới hạn 2 s. SIGTERM ngừng nhận kết nối, chờ tối đa 5 s cho request đang chạy rồi đóng phần còn lại.

Caller được xác thực bằng **user của tiến trình kết nối** do kernel báo (`SO_PEERCRED` /
`getpeereid`), so với `VINK_IDENTITY_CALLER_UID`. Không header, trường body, địa chỉ loopback hay
mạng Docker nào là bằng chứng caller. Thiếu `VINK_IDENTITY_CALLER_UID` thì mọi lời gọi contract
nhận `401 caller_unauthenticated` và readiness là `503`. Health (`/health/live`, `/health/ready`) trả
lời mọi tiến trình tới được socket và không chứa subject/credential.

Khi chạy trong container, App và Identity cần cùng host và chia sẻ thư mục socket (volume), App
chạy bằng uid đã cấu hình. Chế độ mạng (ví dụ mTLS) chưa được thiết kế.

## Cấu hình

| Biến | Dùng cho | Ý nghĩa |
| --- | --- | --- |
| `VINK_IDENTITY_DATABASE_URL` | `serve` | Role runtime `vink_identity_runtime` trên `vink_identity` |
| `VINK_IDENTITY_MIGRATE_DATABASE_URL` | `migrate` | Role migrator `vink_identity_migrator`; không fallback sang URL runtime |
| `VINK_IDENTITY_SOCKET` | `serve` | Đường dẫn socket, tối đa 100 byte |
| `VINK_IDENTITY_CALLER_UID` | `serve` | UID duy nhất được gọi contract; không đặt = đóng |
| `VINK_IDENTITY_AUTHORITY` | `serve` | Không đặt thì chưa có authority. `email-code` và `password` bật từng phương thức. `native` bật cả hai, cho phép đăng ký mật khẩu bằng proof hộp thư. Chế độ `password` chỉ đăng nhập bằng credential đã có. `email-code` và `native` cần mail transport |
| `VINK_IDENTITY_MAIL_TRANSPORT` | `serve` | `resend-api` hoặc `local-outbox` (dev). Bỏ trống mà có `VINK_IDENTITY_LOCAL_OUTBOX` = outbox cục bộ |
| `VINK_IDENTITY_LOCAL_OUTBOX` | `serve` | Thư mục `0700` nhận thư chứa mã (chỉ cục bộ) |
| `VINK_IDENTITY_RESEND_API_KEY_FILE` | `serve`, `resend-api` | File key ngoài repo (`0600`), đọc lại mỗi lần gửi |
| `VINK_IDENTITY_RESEND_FROM` | `serve`, `resend-api` | Địa chỉ gửi thuần thuộc domain đã xác minh |
| `VINK_IDENTITY_RESEND_TIMEOUT_SECONDS` | `serve`, `resend-api` | 1–30, mặc định 10 |
| `VINK_IDENTITY_RESEND_PROXY` | `serve`, `resend-api` | Tùy chọn: proxy CONNECT riêng (`http://host:port`) |
| `VINK_IDENTITY_GLOBAL_CHALLENGE_LIMIT` | `serve` | Trần mã/10 phút trên mọi địa chỉ (mặc định 200) |
| `VINK_IDENTITY_GOOGLE_CLIENT_ID` | `serve`, `native` | Web client OAuth của đúng môi trường. Bỏ trống cả nhóm `GOOGLE` thì đăng nhập Google tắt; đặt một phần thì thoát `2` |
| `VINK_IDENTITY_GOOGLE_REALM` | `serve`, `native` + Resend | Bắt buộc khi cấu hình Google với Resend. `test` hoặc `prod` phải khớp bộ secret. Bỏ biến này với outbox cục bộ |
| `VINK_IDENTITY_GOOGLE_CLIENT_SECRET_FILE` | `serve`, `native` | [Tệp JSON riêng của realm](../../infra/auth-mail/README.md#google-cho-product-web), ngoài repo, UID của Identity, đúng `0600`, đọc lại mỗi lần đổi code. Outbox cục bộ giữ tệp một dòng. Cấm secret nội tuyến |
| `VINK_IDENTITY_GOOGLE_REDIRECT_URI` | `serve`, `native` | Đúng chuỗi đã đăng ký: `https://<host>/api/v1/auth/google/callback`, viết ở dạng chuẩn (host chữ thường hoặc punycode, bỏ cổng 443) |
| `VINK_IDENTITY_GOOGLE_PROXY` | `serve`, `native` | Bắt buộc với endpoint Google thật. Dùng proxy CONNECT riêng (`http://host:port`) tách Resend. Proxy lỗi thì từ chối, không đi thẳng |
| `VINK_IDENTITY_GOOGLE_FIXTURE_TOKEN_URL`, `VINK_IDENTITY_GOOGLE_FIXTURE_JWKS_URL` | `serve`, chỉ bản build `--features google-fixture` | Issuer giả để kiểm chứng. Chỉ nhận đủ cặp trên loopback, với `local-outbox` và không proxy. Bản mặc định thoát `2` khi thấy một trong hai biến |
| `VINK_LOG_FORMAT` | mọi lệnh | `text` (mặc định) hoặc `json`; `RUST_LOG` chỉnh filter |

`vink-identity account disable|enable <subject-uuid>` dùng `VINK_IDENTITY_DATABASE_URL` (role
runtime): disable thu hồi mọi phiên của tài khoản trong cùng transaction; enable không khôi phục
phiên đã thu hồi. `vink-identity account unlink google <subject-uuid> <sub>` gỡ đúng cặp liên kết, thu hồi phiên
Product và giữ phiên Staff; sai cặp thì thoát `2`. Không thao tác contract nào làm các việc này.
`vink-identity maintenance prune` xóa challenge (kèm thư) quá hạn 7 ngày, phiên đã đóng quá 30 ngày và lượt đăng nhập
Google quá hạn 1 ngày (cũng chạy mỗi giờ trong `serve`);
`vink-identity mail status` in số thư chờ, tuổi thư chờ lâu nhất và số thư lỗi trong giờ qua.
`vink-identity mail test <địa-chỉ>` gửi một thư kiểm tra (không mã) qua đúng sender đã cấu hình,
không cần database — kiểm egress/DNS/TLS/credential trước khi bật.

### Token automation

Token cho chương trình (#1279) do người vận hành cấp bằng CLI, dùng cùng `VINK_IDENTITY_DATABASE_URL`:

| Lệnh | Việc |
| --- | --- |
| `vink-identity automation subject create <nhãn>` | Tạo subject, in ID |
| `vink-identity automation token issue <subject> <nhãn> [--days 1..90]` | Cấp token (mặc định 30 ngày) |
| `vink-identity automation token list <subject>` | ID, nhãn, ngày tạo, hạn, trạng thái |
| `vink-identity automation token revoke <token-id>` | Thu hồi một token theo ID |
| `vink-identity automation subject disable <subject>` | Vô hiệu subject và mọi token của nó, không bật lại |

Token rõ chỉ in ra stdout một lần khi cấp, database chỉ giữ hash. Terminal đóng trước khi kịp chép
thì thu hồi theo ID (xem bằng `token list`) rồi cấp lại. Không chuyển stdout của `token issue` vào
log. Mỗi subject có tối đa 2 token còn hiệu lực; không có gia hạn. Đường xác minh không ghi "lần dùng
cuối" mà ghi log `token_id` mỗi lần xác minh thành công. Token không tạo tài khoản, phiên hay thư.

Lưu ID subject cùng nhãn khi tạo. Sau khi khôi phục bản sao lưu cũ, token đã thu hồi hoặc subject
đã vô hiệu có thể hoạt động trở lại. Giữ cổng bot ở App đóng và dừng cấp token trong lúc đối soát.
Trước khi mở lại, thu hồi toàn bộ token còn hiệu lực trong bản khôi phục, áp dụng lại các lần vô
hiệu subject và chỉ cấp mới sau khi xác nhận chủ thể. Xem [runbook bot](../../docs/domains/accounts/bot-operations.md)
và [chốt trước khi quay lui](../../infra/production/README.md#nâng-cấp-và-quay-lui-bot).

Biến của App (`DATABASE_URL`, `VINK_MIGRATE_DATABASE_URL`) không được đọc. Lỗi cấu hình thoát `2`
và không in URL.

## Chạy local

Sau khi chạy [provisioning](../postgres/README.md) (tạo `vink_identity` và hai role):

```bash
VINK_IDENTITY_MIGRATE_DATABASE_URL=postgres://vink_identity_migrator:vink-identity-migrator-local-only@127.0.0.1:55432/vink_identity cargo run -q -p vink-identity -- migrate
```

```bash
mkdir -p -m 700 target/identity && VINK_IDENTITY_DATABASE_URL=postgres://vink_identity_runtime:vink-identity-runtime-local-only@127.0.0.1:55432/vink_identity VINK_IDENTITY_SOCKET=target/identity/identity.sock VINK_IDENTITY_CALLER_UID=$(id -u) cargo run -q -p vink-identity -- serve
```

```bash
curl --unix-socket target/identity/identity.sock http://identity/health/ready
```

Chạy thử authority với outbox cục bộ (mã nằm trong file, không gửi đi đâu; worker ghi file sau commit):

```bash
mkdir -p -m 700 target/identity/outbox && VINK_IDENTITY_AUTHORITY=email-code VINK_IDENTITY_LOCAL_OUTBOX=target/identity/outbox VINK_IDENTITY_DATABASE_URL=postgres://vink_identity_runtime:vink-identity-runtime-local-only@127.0.0.1:55432/vink_identity VINK_IDENTITY_SOCKET=target/identity/identity.sock VINK_IDENTITY_CALLER_UID=$(id -u) cargo run -q -p vink-identity -- serve
```

`serve` không tự migrate: thiếu migration là readiness `pending_migrations`; lịch sử lạ (ví dụ trỏ
nhầm database App) là `diverged`. Readiness còn đòi role đang kết nối không có quyền DDL/superuser
(`checks.role = restricted`): chạy `serve` bằng credential migrator hay operator là `503 privileged`. Với `.env` từ `.env.example`, `cargo xtask db migrate` và `cargo xtask dev` migrate và chạy
Identity (xem development guide). App là consumer duy nhất: nó gửi credential được trình qua
client riêng ([services/vink-app/src/identity](../vink-app/src/identity/client.rs)) và kiểm uid
của server.

## Kiểm chứng

`verify quick` chạy unit test contract (caller, header giả, payload, version, deadline, fixtures,
redaction), chính sách mã email (chuẩn hóa NFC, mã, handle, credential, bảng quyết định thử mã
vét cạn), chính sách retry thư (số lần × loại lỗi) và adapter Resend với HTTP mock (request,
idempotency, phản hồi lỗi), cấu hình và socket. `verify postgres`
chạy thêm [tests/postgres/email_code.rs](tests/postgres/email_code.rs) (mã một lần, đồng thời,
throttle, logout, hết hạn, disable, đổi email, không dò địa chỉ),
[tests/postgres/delivery.rs](tests/postgres/delivery.rs) (outbox cùng transaction, retry/backoff,
lỗi vĩnh viễn, giới hạn lần thử, hủy mã hết hạn, crash/lease/trùng thư, nhiều worker, trần toàn
cục/tài khoản, prune, rollback), [tests/postgres/google_rpc.rs](tests/postgres/google_rpc.rs) (bốn RPC Google
qua socket thật với [issuer giả](tests/support/google_issuer.rs)) và bước đầu-cuối hai binary thật trong
[xtask](../../xtask/src/identity/email_code.rs). `verify api live --scenario google-sign-in` chạy App thật với
Identity thật (`google-fixture`) và cùng issuer giả ở tiến trình riêng. Kiểm local/mock không chứng minh thư đến hộp thư:
gửi thật qua Resend cần kiểm riêng
(xem runbook). `verify postgres` chạy `tests/postgres.rs` và kiểm binary thật trên socket thật với
role đã provision: cấu hình sai, migrate hai lần, sai database/schema, role migrator bị từ chối,
mất kết nối, header gửi dở, SIGTERM/restart, socket cũ, log không lộ credential; và App thật gọi
Identity thật (dừng/khởi động lại độc lập, đọc công khai không phụ thuộc).

## TOTP và mã dự phòng

[RPC riêng](contracts/rpc/v1/README.md) và [vận hành](../../docs/domains/accounts/authentication-operations.md).
Biến `VINK_IDENTITY_TOTP_KEYS_FILE` trỏ tới tệp khóa của Identity. Mặc định không có khóa, nên không thể
thiết lập mới. Mất khóa không bỏ được yêu cầu bước hai trên tài khoản đã bật. Chưa mở ở App hay production.
