# Đăng nhập Product bằng Google — đặc tả

Google là phương thức đăng nhập bổ sung cho Product, đặt trong `vink-identity` như một credential nữa của tài khoản
Vink. Username và mật khẩu vẫn là phương thức chính, mã email vẫn là phương thức dự phòng. Người mới vào bằng Google
không đặt username hay mật khẩu, chỉ chọn họ tên hoặc bút danh.

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | [VDR-AUTH-GOOGLE-SIGN-IN@r1](../../decisions/proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r1.toml) và [VDR-AUTH-REGISTRATION-FLOW@r2](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r2.toml) đều `PRODUCT_CONFIRMED` ngày 22/12/2026 |
| Kiến trúc | `DESIGN_PROPOSED`. [D-05@r1](authentication-authority.md) vẫn `PROVISIONAL` |
| Triển khai | `NOT_IMPLEMENTED`. Chưa có migration, RPC, route hay nút Google |
| Bằng chứng | Đối chiếu source tại `b0d9f73` và chạy thử schema trên PostgreSQL 17.12 ([mục 8](#8-bằng-chứng-và-phần-chưa-kiểm)). Chưa đăng nhập Google thật |

<!-- vdr: active VDR-AUTH-GOOGLE-SIGN-IN@r1 -->
<!-- vdr: active VDR-AUTH-REGISTRATION-FLOW@r2 -->
<!-- vdr: active USER-08@r2 -->
<!-- vdr: active O-12@r2 -->
<!-- vdr: active D-05@r1 -->

**Ngoài phạm vi V1:** Vink Admin, nút Google trong Reader, ứng dụng mobile, tự gỡ liên kết, thêm mật khẩu sau đăng nhập
([#703](https://github.com/loveoverflowcom/vink/issues/703)), Google One Tap và mọi script của Google trên trang Vink.

## 1. Trải nghiệm

| Nội dung | Đăng ký bằng email | Đăng ký bằng Google |
| --- | --- | --- |
| Email | Người dùng nhập | Lấy từ Google |
| Xác minh email | Mã 6 số | Google, hoặc mã 6 số khi Google không có thẩm quyền với địa chỉ |
| Username và mật khẩu | Bắt buộc | Không hỏi, không tự sinh |
| Họ tên hoặc bút danh | Bước hoàn thiện hồ sơ | Tương tự, không điền sẵn tên từ Google |
| Đăng nhập lần sau | Mật khẩu hoặc mã email | Google hoặc mã email |

Luồng ngắn nhất: **Tiếp tục với Google → chọn tài khoản Google → *Bạn muốn mọi người gọi mình là gì?* → hoàn tất.**

| Tình huống | Câu chữ đề xuất |
| --- | --- |
| Nút | Tiếp tục với Google |
| Cần mã (cả tạo mới lẫn liên kết) | Vink đã gửi mã 6 số tới email của tài khoản Google bạn vừa chọn. Nhập mã để tiếp tục. |
| Người dùng hủy ở Google | Bạn đã hủy đăng nhập bằng Google. |
| Google lỗi hoặc quá hạn | Google chưa phản hồi. Hãy thử lại hoặc đăng nhập bằng cách khác. |
| Giao dịch hết hạn, đã dùng hoặc sai trình duyệt | Lượt đăng nhập này không còn hiệu lực. Hãy bấm Tiếp tục với Google lần nữa. |
| Google chưa xác minh email | Google chưa xác minh email này. Hãy đăng ký bằng email. |
| Tài khoản Vink đã liên kết Google khác | Tài khoản Vink này đã liên kết với một tài khoản Google khác. Hãy đăng nhập bằng mật khẩu hoặc mã email. |

Thư của hai trường hợp cần mã có nội dung khác nhau: một bên nói rõ **tạo tài khoản**, một bên nói rõ **liên kết Google với
tài khoản Vink đang có**. Chỉ người giữ hộp thư đọc được khác biệt đó.

## 2. Quy tắc khi Google trả kết quả

Xét theo thứ tự, dừng ở dòng khớp đầu tiên.

| # | Điều kiện | Kết quả |
| --- | --- | --- |
| 1 | `sub` đã liên kết | Đăng nhập tài khoản đó. Không xét email trong token |
| 2 | `email_verified` không phải `true` | Từ chối |
| 3 | Email đã thuộc một tài khoản Vink | Gửi mã `google_link`. Đúng mã mới liên kết và cấp phiên |
| 4 | Email mới, đuôi `@gmail.com` hoặc có claim `hd` | Tạo tài khoản, liên kết và cấp phiên trong một transaction |
| 5 | Email mới, nhà cung cấp khác | Gửi mã `google_sign_up`. Đúng mã mới tạo tài khoản |

- **Không liên kết chỉ vì trùng email.** Quy tắc này giữ [ADR D-05 §8](authentication-authority.md#8-đánh-đổi-bảo-mật-vận-hành-và-chiến-lược-thoát).
  Google chỉ có thẩm quyền với `@gmail.com` và Workspace có `hd`. Với địa chỉ khác, `email_verified` có thể còn `true` dù
  hộp thư đã đổi chủ.
- **Trường hợp 3 và 5 trả cùng một phản hồi.** Nếu khác nhau, người còn giữ tài khoản Google gắn với hộp thư cũ sẽ dò được
  hộp thư đó có tài khoản Vink hay không.
- **Email chuẩn hóa bằng `EmailAddress::parse` hiện có.** Không gộp dấu chấm hay `+` của Gmail. Người từng đăng ký
  `ab@gmail.com` mà Google trả `a.b@gmail.com` sẽ được coi là email mới.
- **Khóa ở Identity và đình chỉ ở App giữ nguyên cách xử lý.** Identity không cấp phiên cho tài khoản bị khóa. App thu hồi
  phiên vừa cấp khi principal bị đình chỉ, như `establish_session` đang làm.

## 3. Thuật ngữ và quyền sở hữu

| Khái niệm | Tên đề xuất trong code/DB | Owner |
| --- | --- | --- |
| Liên kết Google của tài khoản | `account_external_identities` | Identity |
| Giao dịch OAuth dùng một lần | `external_sign_ins` | Identity |
| `sub` đang chờ mã email xác nhận | `external_link_proofs` | Identity |
| Cookie, giới hạn theo mạng, chuyển hướng, bút danh, đình chỉ | `vink-app/src/http/auth.rs` | App |

Subject vẫn là `("vink-identity", account_id)`, nên `principal_bindings`, tác phẩm, nhận xét và phiên giữ nguyên. DB `vink`
không cần migration. Không thêm service, Redis hay database.

## 4. Schema Identity

Bản nháp dưới đây đã chạy sau 15 migration hiện có. PR migration sở hữu tệp thật, số phiên bản và rollback.

```sql
LOCK TABLE email_challenges, mail_deliveries IN SHARE ROW EXCLUSIVE MODE;

ALTER TABLE email_challenges
    DROP CONSTRAINT email_challenges_purpose_check,
    ADD CONSTRAINT email_challenges_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in', 'google_sign_up', 'google_link')),
    DROP CONSTRAINT email_challenges_purpose_account,
    ADD CONSTRAINT email_challenges_purpose_account CHECK (
        purpose IN ('delete_account', 'reset_password') OR
        ((purpose IN ('sign_in', 'register_password', 'google_sign_up', 'google_link'))
            = (account_id IS NULL))),
    ADD CONSTRAINT email_challenges_id_purpose_key UNIQUE (id, purpose);

ALTER TABLE mail_deliveries
    DROP CONSTRAINT mail_deliveries_purpose_check,
    ADD CONSTRAINT mail_deliveries_purpose_check CHECK (purpose IN
        ('sign_in', 'register_password', 'change_email', 'delete_account', 'reset_password',
         'staff_sign_in', 'google_sign_up', 'google_link'));

CREATE TABLE account_external_identities (
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL CHECK (octet_length(provider_subject) BETWEEN 1 AND 255),
    account_id uuid NOT NULL REFERENCES account_emails (account_id) ON DELETE CASCADE,
    linked_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (provider, provider_subject),
    UNIQUE (account_id, provider)
);

CREATE TABLE external_sign_ins (
    id uuid PRIMARY KEY,
    provider text NOT NULL CHECK (provider IN ('google')),
    browser_hash bytea NOT NULL CHECK (octet_length(browser_hash) = 32),
    state_hash bytea NOT NULL CHECK (octet_length(state_hash) = 32),
    nonce text,
    pkce_verifier text,
    created_at timestamptz NOT NULL DEFAULT now(),
    expires_at timestamptz NOT NULL,
    consumed_at timestamptz,
    CHECK (expires_at > created_at),
    CHECK ((consumed_at IS NULL) = (nonce IS NOT NULL)),
    CHECK ((consumed_at IS NULL) = (pkce_verifier IS NOT NULL))
);
CREATE INDEX external_sign_ins_expires_idx ON external_sign_ins (expires_at);

CREATE TABLE external_link_proofs (
    challenge_id uuid PRIMARY KEY,
    purpose text NOT NULL CHECK (purpose IN ('google_sign_up', 'google_link')),
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject text NOT NULL CHECK (octet_length(provider_subject) BETWEEN 1 AND 255),
    target_account_id uuid REFERENCES account_emails (account_id) ON DELETE CASCADE,
    email_generation bigint CHECK (email_generation > 0),
    FOREIGN KEY (challenge_id, purpose)
        REFERENCES email_challenges (id, purpose) ON DELETE CASCADE,
    CHECK ((purpose = 'google_link') = (target_account_id IS NOT NULL)),
    CHECK ((purpose = 'google_link') = (email_generation IS NOT NULL))
);
CREATE INDEX external_link_proofs_target_idx ON external_link_proofs (target_account_id);
```

- **Khóa ngoại trỏ vào `account_emails`.** `retire()` xóa dòng email khi xóa tài khoản, nên liên kết tự mất theo và không cần
  sửa `retire()`. Đổi email chỉ `UPDATE` địa chỉ, nên liên kết còn nguyên.
- **Mục đích nằm trong khóa ngoại.** Mã `sign_in` thường không thể mang bằng chứng liên kết, và bằng chứng tạo tài khoản không
  thể mang tài khoản đích.
- **`target_account_id` nằm ở bằng chứng, không ở `email_challenges.account_id`.** Trần theo tài khoản hiện dùng chung cho đổi
  email và xóa tài khoản. Đặt ở challenge sẽ làm lượt liên kết tiêu hạn mức của hai thao tác đó. Trần 3 mã/địa chỉ/15 phút
  vẫn áp dụng.
- **Nonce và PKCE verifier lưu rõ tới khi tiêu thụ, rồi bị xóa bởi cùng câu `UPDATE`.** Cách này giống mã thư đang chờ gửi. Một
  mình chúng không đổi được phiên: còn cần authorization code, client secret và bí mật trong cookie.
- **`prune`** xóa `external_sign_ins` sau khi hết hạn 1 ngày. `external_link_proofs` mất theo challenge.
- **Rollback** xóa liên kết và challenge của Google, giữ tài khoản, email và phiên. Người chỉ dùng Google vẫn vào được bằng mã
  email. Nâng cấp lại thì phải liên kết lại.

## 5. Giao dịch và khóa

```mermaid
sequenceDiagram
    participant B as Trình duyệt
    participant A as vink-app
    participant I as vink-identity
    participant G as Google
    B->>A: POST /auth/google/start + Origin
    A->>I: google/start
    I-->>A: authorize_url, handle
    A-->>B: authorize_url + cookie Lax
    B->>G: Chọn tài khoản
    G-->>B: 302 về callback
    B->>A: GET /auth/google/callback?state&code
    A->>I: google/complete
    I->>I: T1: tiêu thụ giao dịch, commit
    I->>G: Đổi code, lấy JWKS nếu cần (không giữ kết nối DB)
    I->>I: T2: áp quy tắc mục 2, commit
    I-->>A: phiên | cần mã | từ chối
    A-->>B: 303 /me
```

**T1 · Tiêu thụ.** Khớp `id`, hash cookie và hash `state`. Ở PostgreSQL 17, `RETURNING` trả giá trị sau `UPDATE`, nên phải đọc
nonce và verifier từ hàng đã khóa:

```sql
WITH t AS MATERIALIZED (
    SELECT id, nonce, pkce_verifier FROM external_sign_ins
     WHERE id = $1 AND browser_hash = $2 AND state_hash = $3 AND consumed_at IS NULL
     FOR UPDATE
)
UPDATE external_sign_ins s
   SET consumed_at = clock_timestamp(), nonce = NULL, pkce_verifier = NULL
  FROM t WHERE s.id = t.id AND s.expires_at > clock_timestamp()
RETURNING t.nonce, t.pkce_verifier;
```

T1 commit trước khi gọi Google. Google lỗi thì người dùng bắt đầu lại; không phát lại code.

**T2 · Quyết định.** Giữ thứ tự khóa hiện có: account → khóa advisory của mailbox → proof.

1. Tìm `sub`. Nếu có, khóa account rồi đọc lại liên kết và trạng thái khóa trước khi cấp phiên.
2. Nếu không, khóa chủ email và mailbox, rồi đọc lại chủ email.
3. Có chủ: ghi challenge `google_link` cùng `target_account_id` và `account_emails.generation` hiện tại.
4. Không có chủ và Google có thẩm quyền: chèn account, email `ON CONFLICT DO NOTHING`, liên kết và phiên. Chèn email hoặc
   liên kết được 0 dòng thì `ROLLBACK` toàn bộ và quyết định lại đúng một lần. Lần này email đã có chủ nên rơi vào quy tắc 3,
   hoặc `sub` đã liên kết nên rơi vào quy tắc 1.
5. Còn lại: ghi challenge `google_sign_up`.

**Không gọi `provision_account()`** (`services/vink-identity/src/accounts.rs:1324`). Khi trùng email, hàm này trả tài khoản của
request thắng cuộc. Gắn Google vào kết quả đó chính là liên kết không có xác nhận.

**T3 · Xác nhận mã.** Khóa account đích và mailbox, đọc lại `address` và `generation`, rồi khóa challenge và kiểm mã.
Email đã đổi, tài khoản đã xóa hoặc email mới đã có chủ thì đóng challenge. Liên kết, tài khoản mới (nếu có), tiêu thụ mã và
phiên cùng nằm trong một transaction.

## 6. Hợp đồng đề xuất

### App HTTP

| Request | Thành công | Lỗi |
| --- | --- | --- |
| `POST /api/v1/auth/google/start` `{next?}` | `200 {authorize_url}` + cookie giao dịch | `409 already_signed_in`, `429`, `501`, `503` |
| `GET /api/v1/auth/google/callback?state&code` hoặc `?state&error` | Luôn `303 /me?google=<kết quả>`, kèm `next` nếu có | Lỗi nằm trong `<kết quả>`, không trả JSON |
| `POST /api/v1/auth/google/link/complete` `{code}` | `200 SessionState` như `sign-in/complete` | `422 code_rejected`, `409 challenge_closed`, `409 google_already_linked`, `403 account_disabled`, `403 principal_suspended`, `429`, `503` |

- `<kết quả>` là danh sách đóng: `ok`, `confirm`, `cancelled`, `closed`, `unverified`, `disabled`, `limited`, `unavailable`.
  Không có email, mã lỗi thô hay định danh trong URL. Sửa tay tham số chỉ đổi câu thông báo, không đổi quyền.
- `link/complete` xử lý cả tạo mới lẫn liên kết. App không biết hai trường hợp khác nhau trước khi mã đúng.
- `next` đi trong cookie giao dịch, tối đa 512 byte. App chỉ mã hóa lại thành tham số của `/me`. `safe_internal_next` ở Web
  vẫn là nơi duy nhất quyết định đích, nên callback không thể thành open redirect.
- Web chỉ điều hướng khi `authorize_url` thuộc `https://accounts.google.com`.

| Cookie | Thuộc tính | Lý do |
| --- | --- | --- |
| `__Host-vink_google` | `Secure; HttpOnly; Path=/; SameSite=Lax`, 10 phút | Callback là điều hướng từ Google. `Strict` sẽ làm trình duyệt không gửi cookie |
| `__Host-vink_google_confirm` | `Secure; HttpOnly; Path=/; SameSite=Strict`, theo hạn mã | Chỉ `fetch` cùng site trên `/me` cần cookie này |

Callback là `GET` nên không qua `require_same_origin`. Ràng buộc `state` với cookie là lớp chống CSRF của nó. Phản hồi callback
đặt `Cache-Control: no-store` và `Referrer-Policy: no-referrer`, và xóa cookie giao dịch ở mọi nhánh. Phiên cũ của trình duyệt
bị thay và thu hồi như các đường đăng nhập khác.

### Identity RPC v1 (chỉ thêm)

| Request | Phản hồi |
| --- | --- |
| `POST /identity/v1/google/start` | `authorize_url`, `handle`, `expires_at` |
| `POST /identity/v1/google/complete` `{handle, state, code}` | `authenticated{subject, session}`, `confirm_required{handle, expires_at}` hoặc `rejected{reason}` |
| `POST /identity/v1/google/link/complete` `{handle, code}` | `authenticated{subject, session}` hoặc `rejected{reason}` |

`capabilities` thêm `google`. Tiền tố `/identity/v1/google/` phải có trong `writes()` của Identity và dùng `WRITE_TIMEOUT` ở
App. Thiếu một bên thì RPC bị cắt ở 1,5 hoặc 2 giây, trước khi Google kịp hết hạn 3 giây.

### Google

Authorization Code + PKCE `S256`, scope `openid email`, không xin refresh token. State, nonce và verifier do
`openidconnect` sinh ngẫu nhiên. ID token phải đạt chữ ký, `iss`, `aud`, `exp` và `nonce`. Không ghi code, token, secret, `sub`
hay email vào log.

## 7. Hiệu suất, cấu hình và phát hành

### Ngân sách thời gian

| Giới hạn hiện có | Giá trị | Nguồn |
| --- | --- | --- |
| Pool PostgreSQL của Identity | 10 kết nối, chờ tối đa 3 giây | `packages/store-postgres/src/pool.rs` |
| App chờ RPC ghi | 4,5 giây | `services/vink-app/src/identity/client.rs` |
| Identity xử lý RPC ghi | 5 giây | `services/vink-identity/src/http.rs` |

- **Google có tối đa 3 giây cho cả token lẫn JWKS.** T1 và T2 chia nhau 1,5 giây còn lại, trong khi riêng việc chờ pool có thể tới
  3 giây. Handler phải tính hạn chung từ lúc nhận request và không mở T2 khi không còn đủ thời gian. Nếu không, App đã trả
  `503` mà Identity vẫn commit một phiên không ai cầm.
- **Không giữ kết nối PostgreSQL khi chờ Google.** Giới hạn số request Google đồng thời, đề xuất 8. Hết chỗ thì trả `503` ngay,
  để sự cố Google không ảnh hưởng đăng nhập mật khẩu và mã email.
- **JWKS** cache theo `Cache-Control`, một lượt tải tại một thời điểm. Gặp `kid` lạ thì tải lại tối đa một lần mỗi phút. Không có
  khóa còn hạn thì từ chối.
- **Endpoint Google khai báo tĩnh.** Identity khởi động và báo sẵn sàng khi Google sập.
- Request thường không gọi Google và không đọc thêm bảng nào.

### Cấu hình

| Nơi | Thay đổi |
| --- | --- |
| Identity | `VINK_IDENTITY_GOOGLE_CLIENT_ID`, `_CLIENT_SECRET_FILE` (`0600`), `_REDIRECT_URI`, `_PROXY`. Chỉ hợp lệ với `VINK_IDENTITY_AUTHORITY=native`, vì quy tắc 3 và 5 cần gửi thư |
| App | `VINK_AUTH_GOOGLE`, mặc định `disabled`, và vẫn cần `VINK_AUTH_SIGN_IN=enabled` |
| Giới hạn theo mạng | Bucket riêng cho start, callback và xác nhận mã |
| `infra/auth-mail/squid.conf.example` | Cho thêm `oauth2.googleapis.com:443` và `www.googleapis.com:443`. Trình duyệt tự gọi `accounts.google.com` |
| `infra/auth-mail/check-static.rb` | Sửa cùng PR. Tệp này so khớp chính xác danh sách luật hiện tại |

### Thứ tự PR

| PR | Phạm vi | Điều kiện hoàn tất |
| --- | --- | --- |
| 1 | Quyết định sản phẩm và đặc tả này | Hai VDR đã ký, đặc tả được review |
| 2 | Migration, rollback, transaction, `prune`, lệnh vận hành gỡ liên kết | Ca đồng thời chạy trên PostgreSQL thật |
| 3 | `google.rs`, JWKS, RPC, `identity.proto`, fixture | Issuer giả: sai chữ ký, `aud`, `nonce`, hết hạn, xoay khóa, timeout |
| 4 | Route App, cookie, giới hạn, `docs/api` | Chạy hai binary thật với issuer giả |
| 5 | Nút và màn nhập mã tại `/me`, LayoutSpec | Lane Web. Reader không hiện nút |
| 6 | Egress, consent screen, staging, bật cờ | Đăng nhập Google thật trên HTTPS |

`AuthEntry` và `GuestAuth` dùng chung cho `/me` và Reader, nên PR 5 phải ẩn nút theo ngữ cảnh Reader. Rời trang sang Google ở đó
làm mất nhận xét đang gõ.

### Điều kiện trước khi bật production

- **Cửa sổ bảo trì.** Production đã mở mật khẩu và mã email từ 22/11/2026 ([runbook §3.1](authentication-operations.md#31-production-username-mật-khẩu-và-mã-email)),
  nên migration chạy trên tài khoản thật. Binary Identity cũ báo `diverged` trên schema mới. Diễn tập
  `old_on_result` theo [quy trình phát hành](../../../infra/production/cloudflare-edge.md).
- **Trang chính sách quyền riêng tư công khai.** Google yêu cầu trang này cùng domain với trang chủ và được dẫn từ consent screen.
  Repo chưa có trang đó.
- **Consent screen.** Xác minh domain, tên và logo. Client ID riêng cho staging và production, redirect URI khớp chính xác.
- **Trình duyệt nhúng.** Google chặn OAuth trong WebView. Kiểm Vink mở từ ứng dụng khác và giữ mật khẩu, mã email làm lối thay.
- **Nhật ký ở biên.** App chỉ ghi path. Xác nhận Cloudflare và reverse proxy cũng không lưu query của callback.

### Kiểm thử tối thiểu

| Nhóm | Ca |
| --- | --- |
| Giao dịch | Callback phát lại, hai callback đồng thời, sai `state`, thiếu cookie, hết hạn, `error=access_denied` |
| Tạo và liên kết | Hai request tạo cùng email, cùng `sub`; đăng ký mật khẩu chen giữa; `sub` đã thuộc tài khoản khác |
| Thay đổi giữa chừng | Đổi email, khóa hoặc xóa tài khoản sau khi gửi mã |
| Riêng tư | Quy tắc 3 và 5 trả cùng status, body và cookie. Log không có code, token, `sub` hay email |
| Suy giảm | Google timeout, JWKS lỗi, hết chỗ đồng thời; mật khẩu và mã email vẫn đăng nhập được |
| Tương thích | App mới với Identity cũ và ngược lại; tắt cờ giữ phiên đang có; rollback rồi nâng cấp lại |

## 8. Bằng chứng và phần chưa kiểm

| Phép kiểm | Kết quả | Giới hạn |
| --- | --- | --- |
| 15 migration tại `b0d9f73`, rồi schema mục 4 trên PostgreSQL 17.12 | PASS | DB trống, chưa đo thời gian khóa trên dữ liệu thật |
| Ràng buộc: hai Google cho một tài khoản, một `sub` cho hai tài khoản, sai mục đích, thiếu tài khoản đích | Đều bị từ chối | SQL trực tiếp, chưa qua code Rust |
| Đổi email chen vào lúc xác nhận liên kết | Bên xác nhận chờ khóa, rồi thấy 0 dòng hợp lệ | Hai phiên `psql` |
| Hai request tạo cùng email | Một tài khoản, một liên kết | Hai phiên `psql` |
| Các câu `DELETE` của `retire()` hiện tại | Liên kết và bằng chứng mất theo | Chép câu lệnh, chưa gọi hàm |
| Câu tiêu thụ T1 với hai callback đồng thời | Một bên nhận verifier, bên kia nhận 0 dòng | Hai phiên `psql` |
| Rollback | Constraint, index và bảng trở về như trước | Bản nháp |
| Crate nháp dùng `openidconnect` 4.1.0 với Rust 1.100.1 | Biên dịch được, tải được JWKS thật, token endpoint trả `invalid_client` như dự kiến | Thêm 44 crate vào `Cargo.lock`. Chưa dùng làm căn cứ phát hành |

`NOT_RUN`: đăng nhập Google trọn vòng, luồng Rust, App, Web, trình duyệt, proxy production, tải thật và review bảo mật độc lập.

## 9. Điểm còn mở

1. **Mất cả Google lẫn hộp thư:** chưa có đường khôi phục, vì người vào bằng Google không có mật khẩu.
2. **Google bị chiếm:** V1 chưa cho người dùng tự gỡ liên kết. PR 2 đề xuất lệnh vận hành gỡ liên kết và thu hồi phiên.
3. **Quyết định liên quan chưa ký:** [VDR-AUTH-VERIFIED-EMAIL@r1](../../decisions/proposals/account/VDR-AUTH-VERIFIED-EMAIL.r1.toml) và
   [VDR-AUTH-PASSWORD-ENROLLMENT@r1](../../decisions/proposals/account/VDR-AUTH-PASSWORD-ENROLLMENT.r1.toml) vẫn `PENDING`.

## Nguồn (tra ngày 22/12/2026)

Các trang Google được đọc qua kết quả tìm kiếm, chưa mở trực tiếp.

- Google: [xác minh ID token](https://developers.google.com/identity/gsi/web/guides/verify-google-id-token),
  [OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect),
  [chính sách OAuth 2.0](https://developers.google.com/identity/protocols/oauth2/policies),
  [xác minh thương hiệu](https://developers.google.com/identity/protocols/oauth2/production-readiness/brand-verification).
- [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html): PKCE `S256`, `state` gắn với trình duyệt, redirect URI khớp chính xác.
