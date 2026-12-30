# Đăng nhập Product bằng Google — đặc tả

Google là phương thức đăng nhập bổ sung cho Product, đặt trong `vink-identity` như một credential nữa của tài khoản
Vink. Email và mật khẩu là phương thức chính, mã email là phương thức dự phòng. Người mới vào bằng Google
không đặt mật khẩu, chỉ chọn họ tên hoặc bút danh. App ([#1357](https://github.com/loveoverflowcom/vink/issues/1357)) và form Web ([#1358](https://github.com/loveoverflowcom/vink/issues/1358)) đã đổi sang đăng nhập bằng email; kiểm chứng trình duyệt của #1358 đang chờ chạy.

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | [VDR-AUTH-GOOGLE-SIGN-IN@r3](../../decisions/proposals/account/VDR-AUTH-GOOGLE-SIGN-IN.r3.toml) `PRODUCT_CONFIRMED` ngày 30/12/2026, giữ quy tắc của r2 (26/12/2026) và thêm bước hai. [VDR-AUTH-REGISTRATION-FLOW@r3](../../decisions/proposals/account/VDR-AUTH-REGISTRATION-FLOW.r3.toml) `PRODUCT_CONFIRMED` ngày 26/12/2026 |
| Kiến trúc | `DESIGN_PROPOSED`. [D-05@r1](authentication-authority.md) vẫn `PROVISIONAL` |
| Triển khai | [`vink-identity`](../../../services/vink-identity/README.md) đã có tầng lưu trữ (PR 2), xác minh OIDC và bốn RPC (PR 3). App có cờ `VINK_AUTH_GOOGLE`, bốn route, cookie, hủy lượt và decoder Web (PR 4, [google.rs](../../../services/vink-app/src/http/auth/google.rs)). Cả hai phía mặc định tắt. Product Web có LayoutSpec R3.3 ([google-sign-in-design.md](google-sign-in-design.md)), nút Google và màn nhập mã tại `/me` (PR 5, #1244). Có [overlay và ACL riêng](../../../infra/auth-mail/README.md#google-cho-product-web) cho phần repo của PR 6, chưa triển khai lên host |
| Bằng chứng | Đối chiếu source tại `b0d9f73` và chạy thử schema trên PostgreSQL 17.12 ([mục 8](#8-bằng-chứng-và-phần-chưa-kiểm)). Tầng lưu trữ và bốn RPC có ca kiểm trên PostgreSQL thật, qua Unix socket với issuer giả. App và Identity thật chạy cùng nhau với issuer giả bằng `verify api live --scenario google-sign-in`. Product Web dùng Chrome và issuer giả trong `verify web --scenario google-sign-in`, cũng chạy khi chọn `password`. Chưa đăng nhập Google thật |

<!-- vdr: active VDR-AUTH-GOOGLE-SIGN-IN@r3 -->
<!-- vdr: active VDR-AUTH-REGISTRATION-FLOW@r3 -->
<!-- vdr: active USER-08@r4 -->
<!-- vdr: active O-12@r5 -->
<!-- vdr: active D-05@r1 -->

**Ngoài phạm vi V1:** Vink Admin, nút Google trong Reader, ứng dụng mobile, tự gỡ liên kết, thêm mật khẩu sau đăng nhập
([#703](https://github.com/loveoverflowcom/vink/issues/703)), Google One Tap và mọi script của Google trên trang Vink.

**Identity và App (#1467, #1468), mặc định tắt thiết lập.** Khi tài khoản đã bật [xác thực hai bước](two-factor-authentication.md#3-đăng-nhập), Google chỉ là
bước một và liên kết chỉ được ghi sau bước hai. Lượt chờ kéo dài tối đa 5 phút và kết thúc trước hoặc cùng lúc với giao dịch Google.
Hủy, hết hạn hoặc lỗi khi ghi phiên đều không tạo liên kết mới. Tài khoản chưa bật vẫn dùng luồng dưới đây.

Hai VDR chốt quy tắc sản phẩm. Các lựa chọn về schema, thời hạn OAuth, API và vận hành bên dưới là đề xuất để kiểm chứng.
Không suy phê duyệt từ trường `requires` ([mục 9](#9-điểm-còn-mở)).

## 1. Trải nghiệm

| Nội dung | Đăng ký bằng email | Đăng ký bằng Google |
| --- | --- | --- |
| Email | Người dùng nhập | Lấy từ Google |
| Xác minh email | Mã 6 số | Google, hoặc mã 6 số khi Google không có thẩm quyền với địa chỉ |
| Mật khẩu | Bắt buộc | Không hỏi, không tự sinh |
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
| Sau khi mã đúng, tài khoản Vink đã liên kết Google khác | Tài khoản Vink này đã liên kết với một tài khoản Google khác. Hãy đăng nhập bằng mật khẩu hoặc mã email. |

Thư của hai trường hợp cần mã có nội dung khác nhau: một bên nói rõ **tạo tài khoản**, một bên nói rõ **liên kết Google với
tài khoản Vink đang có**. Chỉ người giữ hộp thư đọc được khác biệt đó.

## 2. Quy tắc khi Google trả kết quả

Xét theo thứ tự, dừng ở dòng khớp đầu tiên.

| # | Điều kiện | Kết quả |
| --- | --- | --- |
| 1 | `sub` đã liên kết | Đăng nhập tài khoản đó. Không xét email trong token |
| 2 | `email_verified` không phải `true` | Từ chối |
| 3 | Email đã thuộc một tài khoản Vink | Gửi mã `google_link`. Đúng mã mới liên kết và cấp phiên |
| 4 | Email mới đã xác minh thuộc miền chính xác `gmail.com` hoặc Google Workspace có `hd` hợp lệ | Tạo tài khoản, liên kết và cấp phiên trong một transaction |
| 5 | Email mới, nhà cung cấp khác | Gửi mã `google_sign_up`. Đúng mã mới tạo tài khoản |

- **Chỉ dùng ID token đã kiểm ở mục 6.** Khóa là `(google, sub)`, phân biệt hoa thường. Nếu đã liên kết A, kể cả khi
  token thiếu email hoặc mang email của B, chỉ xét A. Không đổi email, không chuyển liên kết và không thử B khi A bị khóa.
- **Không liên kết chỉ vì trùng email** ([D-05 §8](authentication-authority.md#8-đánh-đổi-bảo-mật-vận-hành-và-chiến-lược-thoát)).
  Với `sub` mới, cần email qua `EmailAddress::parse` và `email_verified` kiểu boolean bằng `true`. Không gộp dấu chấm hay
  `+` của Gmail. Chỉ tin `hd` là tên miền Workspace hợp lệ từ token đã ký, không suy từ đuôi email hay tham số yêu cầu.
  Với hộp thư bên thứ ba, Google có thể đã xác minh từ trước khi hộp thư đổi chủ.
- **Trước khi mã đúng**, quy tắc 3 và 5 giống nhau cả khi tài khoản bị khóa hoặc đã có Google khác. Giữ cùng status,
  dạng body, redirect, cookie, hạn, giới hạn và lỗi nhập sai. Gửi qua outbox sau commit, đo cả chênh lệch thời gian.
  Chỉ thư trong hộp thư nêu mục đích cụ thể. Không trả về email hay gợi ý tài khoản.
- **Chỉ phiên Product.** Identity chặn tài khoản bị khóa hoặc đã xóa. App kiểm binding, đình chỉ và thu hồi phiên
  không giao được theo `establish_session` (mục 6). Không có đường cấp phiên Staff, chọn purpose hay bỏ qua hai yếu tố Staff.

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

PR 2 áp DDL này trong một transaction bằng migration
[`20261222000000_google_sign_in`](../../../services/vink-identity/migrations/20261222000000_google_sign_in.sql), kèm script hạ schema.
Xem phạm vi thử SQL và kết quả lịch sử ở mục 8.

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
    cancelled_at timestamptz,
    issued_session_id uuid UNIQUE REFERENCES sessions (id) ON DELETE SET NULL,
    CHECK (expires_at > created_at AND expires_at <= created_at + interval '10 minutes'),
    CHECK (cancelled_at IS NULL OR consumed_at IS NOT NULL),
    CHECK (issued_session_id IS NULL OR consumed_at IS NOT NULL),
    CHECK ((consumed_at IS NULL) = (nonce IS NOT NULL)),
    CHECK ((consumed_at IS NULL) = (pkce_verifier IS NOT NULL))
);
CREATE INDEX external_sign_ins_expires_idx ON external_sign_ins (expires_at);

CREATE TABLE external_link_proofs (
    challenge_id uuid PRIMARY KEY,
    sign_in_id uuid NOT NULL UNIQUE REFERENCES external_sign_ins (id) ON DELETE CASCADE,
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

CREATE TABLE external_identity_unlinks (
    id uuid PRIMARY KEY,
    provider text NOT NULL CHECK (provider IN ('google')),
    provider_subject_hash bytea NOT NULL CHECK (octet_length(provider_subject_hash) = 32),
    account_id uuid NOT NULL REFERENCES accounts (id),
    unlinked_at timestamptz NOT NULL DEFAULT clock_timestamp()
);
CREATE INDEX external_identity_unlinks_subject_idx
    ON external_identity_unlinks (provider, provider_subject_hash, unlinked_at DESC);
```

- **Khóa ngoại trỏ vào `account_emails`.** `retire()` xóa dòng email khi xóa tài khoản, nên liên kết tự mất theo. Đổi email
  chỉ `UPDATE` địa chỉ, nên liên kết còn nguyên. Trước khi xóa, `retire()` đóng proof và các lượt đã cấp phiên cho tài khoản.
- **Hàng rào gỡ liên kết.** `external_identity_unlinks` giữ `SHA-256` của `(provider, sub)`, không giữ `sub`. T2 và T3 từ chối
  lượt bắt đầu trước lần gỡ, kể cả lượt đang đổi code. Dòng của lệnh vận hành là dấu kiểm toán. Dòng của tài khoản đã xóa
  chỉ cần cho lượt dở nên `prune` bỏ sau một ngày.
- **Khóa bảng khi nâng cấp.** Ngoài hai bảng ở câu `LOCK`, khóa ngoại mới còn chặn ghi `accounts`, `account_emails` và
  `sessions` tới khi commit.
- **Mục đích nằm trong khóa ngoại.** Mã `sign_in` thường không thể mang bằng chứng liên kết, và bằng chứng tạo tài khoản không
  thể mang tài khoản đích.
- **`target_account_id` nằm ở bằng chứng, không ở `email_challenges.account_id`.** Trần theo tài khoản hiện dùng chung cho đổi
  email và xóa tài khoản. Đặt ở challenge sẽ làm lượt liên kết tiêu hạn mức của hai thao tác đó. Trần 3 mã/địa chỉ/15 phút
  vẫn áp dụng.
- **Thời hạn cố định.** Mỗi lượt có bí mật trình duyệt riêng, chỉ lưu hash. Tiêu thụ hoặc hủy xóa nonce và
  verifier ngay. `prune` xóa cả hai khi hết hạn, đóng proof và hủy thư còn đợi, xóa dòng giao dịch sau một ngày.
  Xóa proof khi kết thúc. Giữ bộ đếm chống lạm dụng theo chính sách hiện có. Đổi email, xóa hay khóa phải đóng
  proof cũ kể cả khi sau đó địa chỉ quay lại hoặc tài khoản được mở khóa.
- **Nâng cấp** không dò email để điền liên kết cho tài khoản cũ. Thử dữ liệu đã có mật khẩu, chỉ OTP, bị khóa, đã xóa,
  phiên Product/Staff, challenge và thư chờ. Không sửa migration đã áp dụng. Giữ phân quyền
  [migrator và runtime của Identity](../../architecture/identity-database-boundaries.md).
- **Tắt cờ trước** để dừng cả start, callback và xác nhận, vô hiệu lượt dở trước khi mở lại. Giữ đường hủy, mật khẩu,
  mã email, phiên đã giao và liên kết. Hạ schema là thao tác riêng có mất dữ liệu liên kết. Sau khi dừng ghi và sao lưu,
  xóa riêng challenge/thư Google và các bảng mới, trả constraint và ledger về phiên bản tương ứng. Giữ tài khoản, email,
  mật khẩu, phiên cũ và bằng chứng khác. Kiểm đăng nhập bằng mã email rồi nâng lại, lúc này cần liên kết lại.

## 5. Giao dịch và khóa

```mermaid
sequenceDiagram
    participant B as Trình duyệt
    participant A as vink-app
    participant I as vink-identity
    participant G as Google
    B->>A: POST /api/v1/auth/google/start + Origin
    A->>I: google/start
    I-->>A: authorize_url, handle
    A-->>B: authorize_url + cookie Lax
    B->>G: Chọn tài khoản
    G-->>B: 302 về callback
    B->>A: GET /api/v1/auth/google/callback?state&code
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

Không khớp thì dừng, không tiêu thụ lượt khác. T1 commit trước mọi I/O tới Google. Với lỗi từ Google đã khớp
`state`, đánh dấu hủy trong T1 và dừng, không đổi code. Lỗi mạng hoặc không rõ kết quả commit thì không phát lại
code. Chỉ tiếp tục khi chính lần gọi này nhận đủ hai giá trị và biết T1 đã commit.

**T2 · Quyết định.** Sau khi kiểm ID token, dùng thứ tự khóa thống nhất với `accounts.rs` và `accounts/deletion.rs`.
Tra trước để biết account cần khóa, rồi khóa account → advisory của mailbox nếu dùng → lượt OAuth → challenge/proof.
Đọc lại dữ liệu sau khi khóa. Luôn kiểm thời gian thực sau khi chờ khóa, kể cả lúc ghi. Không giữ kết nối DB qua I/O mạng.
T3 giữ lượt OAuth trong lúc chờ địa chỉ duy nhất. Vì vậy đăng ký và đổi email phải đóng proof `google_sign_up` của địa chỉ
trước khi ghi địa chỉ, và xóa tài khoản phải khóa lượt đã cấp phiên trước khi xóa phiên. `prune` bỏ qua lượt đang bị khóa.

1. Nếu `sub` đã liên kết, khóa account và đọc lại đúng cặp. Nếu liên kết vừa mất, đóng lượt, không thử email. Chỉ cấp
   phiên cho account còn hoạt động.
2. Với `sub` mới, áp quy tắc 2 trước khi tra email. Kiểm lại cả chủ email lẫn liên kết sau khi khóa. Nếu đổi chủ,
   rollback trước khi lấy khóa khác. Không dựa vào advisory lock để loại trừ mọi writer đổi địa chỉ.
3. Quy tắc 3 hoặc 5 tạo challenge, proof gắn lượt OAuth và outbox trong cùng transaction. Với `google_link`, chụp
   đúng `target_account_id`, địa chỉ trên challenge và `account_emails.generation`. Một lượt chỉ có một proof.
4. Quy tắc 4 chèn account, email, liên kết và phiên trong cùng transaction. Nếu email hoặc liên kết không chèn được
   do cạnh tranh, rollback cả account. Chỉ khi biết chắc đã rollback mới được xét lại từ đầu tối đa một lần trong hạn.
   Còn xung đột thì đóng lượt. Không dùng `provision_account()` vì hàm đó có thể trả account thắng cuộc khi trùng email.

**T3 · Xác nhận mã.** Cần cả bí mật của lượt và `ChallengeHandle` riêng. Không lấy email, `sub`, purpose hay account từ
client. Cùng thứ tự khóa với T2, kiểm lượt, proof và challenge cùng mục đích. Mã 6 số, tối đa 5 lần, hạn 10 phút
và hết hiệu lực khi lượt hết hạn. Ghi nhận lần sai dù từ chối, không gia hạn. Khi mã đúng, kiểm lại cả hai chiều liên kết,
trạng thái account, địa chỉ và generation. Với `google_sign_up` email vẫn phải trống. Không đổi đích, đổi purpose
hay tự nối vào account thắng cuộc. Nếu dữ kiện đã đổi hoặc đụng unique, bỏ toàn bộ ghi dở qua savepoint và commit
đóng mã. Thành công thì tiêu thụ mã, tạo account nếu cần, liên kết và cấp phiên trong cùng transaction.

**Hủy và phiên trả muộn.** T2 và T3 chỉ ghi khi lượt đã qua T1, còn hạn, chưa hủy và chưa cấp phiên. Ghi
`issued_session_id` cùng phiên Product bằng cập nhật có điều kiện, sai số dòng thì rollback. FK chỉ kiểm ID.
Identity cố định `SessionPurpose::Product` khi cấp và khi thu hồi theo lượt. Hủy theo handle đã kiểm bí mật,
khóa cùng dòng, đánh dấu `cancelled_at`,
tiêu thụ nếu cần, đóng proof và thu hồi phiên vừa cấp cho lượt đó nếu có. Hủy lặp lại an toàn. Hủy thắng thì
T2/T3 muộn không thể cấp phiên. Nếu commit thắng, hủy không hoàn tác account hoặc liên kết đã ghi. Khi mất phản hồi,
đọc lại phiên, không cấp lần hai. Lệnh gỡ liên kết vận hành phải kiểm quyền, đúng cặp, vô hiệu lượt và proof cũ
kể cả callback đang đổi code, thu hồi phiên và ghi dấu kiểm toán không chứa bí mật.

## 6. Hợp đồng đề xuất

### App HTTP

| Request | Thành công | Lỗi |
| --- | --- | --- |
| `POST /api/v1/auth/google/start` `{next?}` | `200 {authorize_url}` + cookie giao dịch | `409 already_signed_in`, `429`, `501`, `503` |
| `GET /api/v1/auth/google/callback?state&code` hoặc `?state&error` | `303 /me?google=<kết quả>`, kèm `next` hợp lệ nếu có | Cũng `303`, mã đóng bên dưới |
| `POST /api/v1/auth/google/link/complete` `{code}` | `200 SessionState` như `sign-in/complete` | `422 code_rejected`, `409 challenge_closed`, `409 google_already_linked`, `409 already_signed_in`, `403 account_disabled`, `403 principal_suspended`, `429`, `501`, `503` |
| `DELETE /api/v1/auth/google` | `204` hủy lượt đang chờ, không gỡ liên kết | `503` nếu chưa xác nhận được hủy |

- Cả hai POST và DELETE qua `require_same_origin` với Product Origin chính xác, sai trả `403`. Không cache bất kỳ phản hồi nào.
  Chỉ GET callback nhận điều hướng từ Google. Đặt ngoài `wire::negotiate` để nhận `Accept: text/html`. Chặn HEAD
  trước hành vi có hiệu ứng. Không nới Origin ở các route khác. Dùng `Referrer-Policy: no-referrer` và `no-store` cả khi lỗi.
- Callback nhận đúng một `state` và đúng một trong `code` hoặc `error`, giá trị có giới hạn, không rỗng hay lặp.
  Bỏ qua tham số mở rộng, không dùng `error_description` hoặc URI trả về. Sai cookie, sai state, đã dùng, quá hạn
  hay đầu vào mơ hồ → `closed`. Không xóa cookie của lượt mới khi callback cũ sai state. Với state hợp lệ,
  `access_denied` → `cancelled`, lỗi nhà cung cấp → `unavailable`. Cả hai đi qua T1.
- Các kết quả còn lại là `ok`, `confirm`, `unverified`, `disabled`, `suspended`, `limited`, `unavailable`.
  Nếu đã có phiên thì đóng lượt, nếu không kiểm tra được thì trả `unavailable`.
  Đây chỉ là gợi ý giao diện. Tại `/me` đọc lại `GET /api/v1/auth/session` với `SessionOwner`, bỏ phản hồi cũ, đồng bộ tab.
  Chỉ đi tiếp khi server xác nhận phiên và đã hoàn thiện hồ sơ. Không tin `google=ok` hoặc tạo phiên từ query.
- `next` tối đa 512 byte, tách khỏi state và redirect URI. Chỉ nhận đích Product trong danh sách của
  [`safe_internal_next`](../../../packages/public-url/src/next.rs), kiểm lại ở Web trước khi đi tiếp. App luôn redirect
  về `/me`, mã hóa từng tham số một lần, bỏ đích không hợp lệ. Không phản chiếu query callback hay đưa bí mật vào URL.

| Cookie | Thuộc tính | Nội dung |
| --- | --- | --- |
| `__Host-vink_google` | `Secure; HttpOnly; Path=/; SameSite=Lax`, tối đa 10 phút | Handle gồm ID và bí mật ngẫu nhiên 256 bit, kèm `next` không tin cậy. Giữ qua bước mã |
| `__Host-vink_google_confirm` | `Secure; HttpOnly; Path=/; SameSite=Strict`, theo hạn mã | Handle riêng của challenge, App chỉ dùng khi xác nhận từ `/me` |

Kiểm lại trạng thái khách ở start, callback và xác nhận theo `require_registration_guest`. Không nhận Bearer thay cookie,
từ chối cookie trùng, phiên có sẵn kể cả `needs_principal` hoặc không kiểm được phiên. Không thay hay thu hồi phiên của tab khác.
Khi vào lượt mới, đăng nhập bằng cách khác hoặc logout, App hủy lượt đang chờ ở Identity (mục 5), kể cả khi chưa có
cookie phiên. Chưa xác nhận hủy thì giữ handle để thử lại, không báo đã đăng xuất. Xóa cookie tạm đúng lượt khi kết thúc.
`AuthLane` và generation ở Web không thay thế kiểm tra phía server.

Chỉ giao cookie phiên sau khi App kiểm subject và binding qua `establish_session`. Đình chỉ hoặc không đọc được directory
thì thu hồi phiên mới, không giao cookie và phân biệt hai lỗi. Hai DB không commit chung. Quyết định từ chối của App
không xóa liên kết đã được xác nhận ở Identity. Giữ kiểm tra phiên và đình chỉ cho mọi request sau đó, kể cả phản hồi
cũ đến sau logout. Kiểm riêng trường hợp hai tab nhận `Set-Cookie` ngược thứ tự trước khi phát hành.

### Identity RPC v1 (chỉ thêm)

| Request | Phản hồi |
| --- | --- |
| `POST /identity/v1/google/start` | `authorize_url`, `handle`, `expires_at` |
| `POST /identity/v1/google/complete` `{handle, state, code}` hoặc `{handle, state, error}` | `authenticated{subject, session}`, `confirm_required{challenge, expires_at}` hoặc `rejected{reason}` |
| `POST /identity/v1/google/link/complete` `{handle, challenge, code}` | `authenticated{subject, session}` hoặc `rejected{reason}` |
| `POST /identity/v1/google/cancel` `{handle}` | `cancelled` kể cả khi lượt đã đóng, không trả dữ kiện account |

- Đề xuất thêm `optional bool google_available` trong `SessionState` Product trả cho khách khi đọc phiên.
  Chỉ `true` mới hiện nút. Thiếu trường hoặc lỗi capability thì ẩn nút, vẫn kiểm lại cờ trên mỗi thao tác.
- Chỉ [RPC riêng](../../../services/vink-identity/contracts/rpc/v1/README.md) qua Unix socket, kiểm UID hai chiều.
  Thêm `operations.google` vào capabilities và decoder App. Thiếu capability, không cấu hình hoặc giá trị lạ thì đóng
  Google, không hạ cấp sang đường auth khác. Tách từ chối nghiệp vụ, rate limit, chưa cấu hình và lỗi phụ thuộc.
  Không có nhánh hợp lệ thì không cấp quyền. Không mở rộng tập yếu tố Staff.
- Bảng mô tả ý nghĩa. RPC và API Product có body theo [hợp đồng Protobuf](../../architecture/protobuf-api-contracts.md)
  và JSON tương thích. Dùng `oneof` cho kết quả, `optional` cho hiện diện, giữ số trường, fixture thành công và
  từng lỗi ở cả hai codec. Cập nhật `identity.proto`, `auth.proto` Product, decoder, [catalog](../../../services/vink-app/contracts/http/v1/catalog.toml)
  và mã sinh với `cargo xtask proto generate`, `cargo xtask api-reference`. Ghi callback là redirect không có DTO.
- Thêm tiền tố `/identity/v1/google/` vào `writes()` của Identity và dùng `WRITE_TIMEOUT` ở App. Thiếu một bên thì
  RPC có thể bị cắt ở 1,5 hoặc 2 giây, trước khi Google kịp hết hạn 3 giây.

### Google

1. Authorization Code, PKCE `S256`, `scope=openid email`, không xin offline hay refresh token. Sinh mới state, nonce và
   verifier độc lập cho từng lượt. Không gửi verifier ở bước authorize. Web phân tích URL và chỉ đi đến
   `https://accounts.google.com/o/oauth2/v2/auth`, không userinfo hay fragment. Dùng cùng `redirect_uri` cố định khi
   authorize và đổi code, không dựng từ Host hoặc forwarded headers.
2. Chỉ Identity đổi code một lần bằng TLS, không theo redirect. Dùng thư viện OIDC kiểm chữ ký theo thuật toán cho phép
   và JWKS Google cố định. Không lấy URL khóa từ token. Chỉ nhận `iss` đúng `https://accounts.google.com` hoặc
   `accounts.google.com` (cùng provider), `aud` chỉ dành cho Web client môi trường này, `azp` nếu có phải khớp.
   Kiểm `exp`, `iat`, nonce của lượt, `sub` ASCII 1–255 ký tự nguyên dạng. Thiếu hoặc sai thì dừng trước T2.
3. Bỏ token sau khi kiểm, không gọi UserInfo. Không thu tên, ảnh, liên hệ. Không ghi query, Location chứa state,
   cookie, OTP, code, token, secret, `sub` hay email vào log, trace, lỗi, analytics hoặc cache. App chỉ nhận
   subject Vink và kết quả cần thiết. Không trả handle cho JavaScript.

## 7. Hiệu suất, cấu hình và phát hành

### Ngân sách thời gian

| Giới hạn hiện có | Giá trị | Nguồn |
| --- | --- | --- |
| Pool PostgreSQL của Identity | 10 kết nối, chờ tối đa 3 giây | `packages/store-postgres/src/pool.rs` |
| App chờ RPC ghi | 4,5 giây | `services/vink-app/src/identity/client.rs` |
| Identity xử lý RPC ghi | 5 giây | `services/vink-identity/src/http.rs` |

- **Google có tối đa 3 giây cho cả token lẫn JWKS** trong hạn chung dưới 4,5 giây, kể cả đợi pool, khóa và
  truyền RPC. Giới hạn từng bước theo thời gian còn lại, chừa thời gian commit và trả lời. Không mở T2 khi hết
  ngân sách. Timeout không chứng minh rollback, phải xử lý cả trường hợp mất trả lời sau commit (mục 5).
- **Không giữ kết nối PostgreSQL khi chờ Google.** Giới hạn số request Google đồng thời, đề xuất 8. Hết chỗ thì trả `503` ngay,
  để sự cố Google không ảnh hưởng đăng nhập mật khẩu và mã email.
- **JWKS** cache theo `Cache-Control`, một lượt tải tại một thời điểm. Gặp `kid` lạ thì tải lại tối đa một lần mỗi phút.
  Tải lỗi thì chờ 5 giây mới hỏi Google lần nữa. Không có khóa còn hạn thì từ chối. Giới hạn kích thước token và JWKS.
  Từ chối thuật toán lạ, `kid` không khớp hoặc mơ hồ.
- **Endpoint Google khai báo tĩnh.** Identity khởi động và báo sẵn sàng khi Google sập.
- Request thông thường không gọi Google. Giữ nguyên đường kiểm phiên. Không đọc bảng Google khi không có lượt cần xử lý.

### Cấu hình

| Nơi | Thay đổi |
| --- | --- |
| Identity | Nhóm `VINK_IDENTITY_GOOGLE_` gồm `CLIENT_ID`, `CLIENT_SECRET_FILE`, `REDIRECT_URI`, `PROXY` và `REALM` khi dùng Resend. Chỉ với `VINK_IDENTITY_AUTHORITY=native` và mail sẵn sàng. Mặc định tắt. Từ chối cấu hình một phần, sai môi trường hay thiếu bảo vệ tệp |
| App | `VINK_AUTH_GOOGLE` mặc định `disabled`. Cần cả `VINK_AUTH_SIGN_IN=enabled` và capability Identity. Web chỉ hiện nút khi App báo khả dụng. Mất Google không làm mất lối mật khẩu và mã email |
| Giới hạn | Bucket theo mạng riêng từng thao tác, giới hạn tổng và theo địa chỉ cho OTP. Không dùng bucket Staff |
| Egress | Proxy riêng theo [`google-squid.conf.example`](../../../infra/auth-mail/google-squid.conf.example), không thêm host Google vào ACL Resend. Đổi cùng lúc với `infra/auth-mail/check-static.rb` và overlay `auth-google`. Chỉ CONNECT tới `oauth2.googleapis.com:443` và `www.googleapis.com:443` từ Identity cho token và JWKS. Chặn mạng riêng, không đi thẳng khi proxy lỗi. Browser tự gọi `accounts.google.com` |

Secret chỉ mount đọc cho Identity (`0600`, đúng owner), tách khóa Resend. Cấu hình mẫu, issue và bằng chứng chỉ ghi
tên biến hoặc tham chiếu bí mật. Không đưa giá trị vào Git, biến build, command line, HTML, Web, App, Worker hay Staff.

### Thứ tự PR

| PR | Phạm vi | Điều kiện hoàn tất |
| --- | --- | --- |
| 1 | Quyết định sản phẩm và đặc tả này | Hai VDR đã ký, đặc tả được review |
| 2 | Identity, migration và phục hồi, T1–T3, hủy, outbox, `prune`, lệnh vận hành gỡ liên kết | Ca đồng thời, nâng cấp và phục hồi trên PostgreSQL thật. Chưa mở Google |
| 3 | OIDC, JWKS, cấu hình Identity, RPC, `identity.proto`, fixture và decoder App | Issuer giả và socket thật, sai chữ ký, `aud`, nonce, hết hạn, xoay khóa, timeout. Không mở mạng thật |
| 4 | Route App, gate, cookie, hủy, giới hạn, hợp đồng Product và decoder Web | Hai binary thật với issuer giả, cả callback trình duyệt và hai codec của API |
| 5 | LayoutSpec và UI Product Web tại `/me` | Kiểm browser với issuer giả. Không có nút trong Reader hoặc Staff |
| 6 | Egress, cấu hình theo môi trường, runbook và kiểm chứng staging | Đăng nhập Google thật trên HTTPS staging khi đã được phép. Production vẫn tắt |

Việc chuẩn bị Google Cloud và soạn LayoutSpec có thể bắt đầu sau PR 1. Chốt host, callback, project, trang công khai và
đầu mối vận hành trước thử thật. Mô tả bố cục và trạng thái trước khi code UI. `AuthEntry` và `GuestAuth` dùng chung cho
`/me` và Reader, nên truyền rõ ngữ cảnh để tránh mất nhận xét đang gõ. Dùng [quy cách nút của Google](https://developers.google.com/identity/branding-guidelines),
không nhúng SDK. Sáu PR là thứ tự thay đổi repo. Cấu hình bên ngoài, thu thập bằng chứng và quyết định kích hoạt
là việc riêng, không được cấp quyền chỉ nhờ merge.

### Điều kiện trước khi bật production

- **Bảo trì khi đổi schema, kể cả lúc cờ Google tắt.** [Runbook §3.1](authentication-operations.md#31-production-username-mật-khẩu-và-mã-email)
  ghi nhận production mở mật khẩu và mã email ngày 22/11/2026. Coi đây là dữ liệu thật. Binary Identity cũ gặp
  migration lạ sẽ báo `diverged`. Đo thời gian giữ khóa, diễn tập `old_on_result`, `new_on_result`, backup và restore
  theo [quy trình phát hành](../../../infra/production/cloudflare-edge.md). Không rolling khi cặp binary/schema không đạt.
  Dừng ghi và drain cả worker gửi thư trước khi đổi schema hoặc khôi phục.
- **Google Cloud.** Mỗi môi trường dev, staging, production có project và Web OAuth client riêng. Đặt đối tượng thử,
  chủ project và liên hệ hỗ trợ. Đăng ký chính xác `https://<host-product>/api/v1/auth/google/callback` theo môi trường,
  không wildcard, không host Staff. Kiểm quyền sở hữu domain, consent, tên, logo và tình trạng xác minh thương hiệu.
- **Trang công khai.** Trang chủ trên domain đã xác minh phải mô tả sản phẩm và dẫn tới điều khoản và chính sách
  quyền riêng tư. Chính sách cùng domain với trang chủ, được dẫn từ consent screen, nói rõ dữ liệu Google được
  đọc, dùng, lưu, chia sẻ và xóa thế nào. Kiểm URL công khai không cần phiên, không coi trang cài đặt là chính sách.
  Chủ sản phẩm đã ký toàn văn `/privacy` và `/terms`. Hai trang còn hiển thị bản nháp cho tới khi đáp ứng
  [điều kiện công bố](legal-pages-design.md#toàn-văn-và-điều-kiện-công-bố) và ghi ngày hiệu lực.
- **HTTPS staging.** Dùng tài khoản thử được phép, kiểm trình duyệt ngoài, hủy, callback, OTP thật và đăng xuất.
  Không điều hướng OAuth trong WebView nhúng. Giữ mật khẩu, mã email và hướng dẫn mở trình duyệt ngoài.
  Xác nhận cả Cloudflare, proxy và ứng dụng không lưu query callback, không cache redirect.
- **Quyết định vận hành riêng.** Cần bằng chứng kiểm bảo mật, người phụ trách xoay và thu hồi secret, theo dõi lỗi
  theo nhóm không định danh, diễn tập tắt cờ và đường phục hồi. Chỉ người được giao mới cấu hình thật hoặc bật production.

### Kiểm thử tối thiểu

| Nhóm | Ca |
| --- | --- |
| Giao dịch | Callback lặp, đồng thời, HEAD, sai hoặc trùng state/cookie, code kèm error, hết hạn khi đợi khóa, `access_denied`, OTP sai 5 lượt, phát lại sau commit |
| Định danh | `sub` đã nối A kèm email B hoặc thiếu email. `sub` mới với email chưa xác minh, Gmail, Workspace, `hd` rỗng, hộp thư bên thứ ba đổi chủ. Không cấp phiên Staff |
| Tạo và liên kết | Cùng email, cùng `sub`, đăng ký mật khẩu chen giữa, đổi email đi rồi về, khóa, xóa, gỡ liên kết. Kiểm cả số account, liên kết, phiên và thư sau rollback |
| Phiên | Đăng nhập ở tab khác, logout giữa T1 và T2, hủy lúc chờ OTP, mất phản hồi sau commit, đình chỉ và directory lỗi. Thử cookie cũ sau logout, không chỉ kiểm UI |
| Riêng tư | Quy tắc 3 và 5 khi sai mã hoặc bị giới hạn. Kiểm log, cache, redirect, Origin, `next` mã hóa lồng và URL Google giả |
| Suy giảm | Google timeout, JWKS lỗi, hết chỗ đồng thời, proxy hỏng. Mật khẩu và mã email vẫn đăng nhập được |
| Tương thích | Cặp App/Identity cũ và mới trên schema tương thích, JSON và Protobuf, tắt cờ giữ phiên đã giao, hạ schema rồi nâng cấp lại |

## 8. Bằng chứng và phần chưa kiểm

Khi review trên base `ded2bc56`, trích nguyên văn hai khối SQL ở mục 4 và 5 trên PostgreSQL 17.11 tạm,
sau 15 migration Identity. Dữ liệu giả gồm tài khoản mật khẩu, chỉ OTP, bị khóa, đã xóa, hai loại phiên và thư chờ.
Rollback transaction DDL rồi áp lại giữ nguyên dữ liệu của bảy bảng đã so. T1 chạy trên hai kết nối chỉ trả một
cặp nonce và verifier. Sai state, hết hạn và phát lại đều trả 0 dòng. Đã kiểm unique hai chiều, purpose của proof,
một proof mỗi lượt, generation cũ và cascade khi xóa email. Chưa kiểm migration hạ phiên bản, mã Rust hay T2/T3 thật.

Kết quả lịch sử của bản nháp tại `24d04a6d`, trước khi bổ sung ràng buộc hủy và phiên ở mục 4.
Không dùng các kết quả đó để xác nhận DDL đã sửa hay runtime.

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

Từ PR 2, ca kiểm PostgreSQL thật cho migration, hạ và nâng lại schema, T1–T3, tranh chấp có thứ tự cưỡng bức, hủy, gỡ liên kết
và `prune` nằm ở [`google_sign_in.rs`](../../../services/vink-identity/tests/postgres/google_sign_in.rs), chạy bằng
`cargo xtask verify postgres identity`. Lane `lifecycle` chạy lệnh gỡ và `prune` trên binary thật với role runtime.

Từ PR 3, [`google_rpc.rs`](../../../services/vink-identity/tests/postgres/google_rpc.rs) đi trọn `start → complete → link/complete → cancel`
qua Unix socket với issuer giả tự ký token, ở cả JSON và Protobuf. `cargo xtask verify api live --scenario identity-rpc` kiểm binary mặc định
tới một proxy CONNECT từ chối mọi kết nối, vì bản mặc định không nhận issuer khác Google.

Từ PR 4, `cargo xtask verify api live --scenario google-sign-in` chạy `vink-app` và `vink-identity` thật trên hai database với
issuer giả đó ở tiến trình riêng, `vink-identity` build bằng feature `google-fixture`. Các ca gồm callback kiểu trình duyệt, HEAD, state và cookie
sai, hai nhánh mã, hai tab, dùng lại cookie sau logout, đình chỉ, khóa tài khoản, tắt cờ riêng từng phía và Identity dừng
([google_sign_in.rs](../../../xtask/src/identity/email_code/google_sign_in.rs)). Client của lane tự giữ cookie, nên chưa kiểm thứ tự
trình duyệt áp hai `Set-Cookie`. Phía server, phiên của lượt bị thay đã thu hồi, nên cookie đến sau không mở được phiên cũ.

[Ca Chrome](../../../apps/vink-web/e2e/google-sign-in-smoke.mjs) dùng App, Identity và PostgreSQL riêng.
Trình duyệt chặn điều hướng ra Google, sau đó quay về callback của App với mã do issuer cục bộ cấp.
Ca này kiểm nút ở `/me`, nhận xét dở trong Reader, hai nhánh mã email và đồng bộ tab sau callback.
Khi hai phản hồi về ngược thứ tự, Chrome có thể ghi đè cookie hợp lệ bằng cookie đã thu hồi.
Cả hai tab phải trở về màn đăng nhập và API tài khoản phải từ chối cookie đến muộn.

[Kiểm tra hai listener](../../../infra/auth-mail/check-proxy.sh) dùng Squid và TLS trên mạng cô lập.
Lane `identity-rpc` kiểm tệp theo realm. Lane `google-sign-in` còn chạy callback với proxy từ chối
và kiểm hai lối đăng nhập cũ qua App. Xem [runbook](authentication-operations.md#32-google-cho-product-web).

Khi App tắt Google và Identity vẫn hoạt động, lane kiểm mã đúng bị từ chối, hủy lượt chờ,
phát lại trên App đang bật, giữ phiên đã giao và OTP vào đúng subject tạo bằng Google.
[Diễn tập PostgreSQL #1247](https://github.com/loveoverflowcom/vink/issues/1247#issuecomment-8037230458)
trên cặp `d11c0706` → `368078b6` cho thấy App và Identity cũ đều trả `503 diverged`
trên schema mới. Phải [bảo trì và kiểm phục hồi](authentication-operations.md#32-google-cho-product-web)
cho cặp này. Tắt cờ giữ liên kết, hạ schema làm mất liên kết.

[Review bảo mật #1246](https://github.com/loveoverflowcom/vink/issues/1246#issuecomment-8036793100)
độc lập trên `b2f1f0c4`, tự rà phần sửa `a4d0098d`. Còn thiếu kiểm tra log, cache và
chênh lệch thời gian tại host. `NOT_RUN` với Google thật, proxy production và tải thật.

## 9. Điểm còn mở

1. **Mất cả Google lẫn hộp thư.** Người đăng ký mới bằng Google không có mật khẩu và chưa có đường khôi phục này.
2. **Google bị chiếm:** V1 chưa cho người dùng tự gỡ liên kết. PR 2 đề xuất lệnh vận hành gỡ liên kết và thu hồi phiên.
3. **Quyết định liên quan chưa ký:** [VDR-AUTH-VERIFIED-EMAIL@r1](../../decisions/proposals/account/VDR-AUTH-VERIFIED-EMAIL.r1.toml) và
   [VDR-AUTH-PASSWORD-ENROLLMENT@r1](../../decisions/proposals/account/VDR-AUTH-PASSWORD-ENROLLMENT.r1.toml) vẫn `PENDING`.

## Nguồn (tra ngày 22/12/2026)

Đã đối chiếu trực tiếp tài liệu nhà cung cấp và RFC khi review.

- Google: [xác minh ID token](https://developers.google.com/identity/gsi/web/guides/verify-google-id-token),
  [OpenID Connect](https://developers.google.com/identity/openid-connect/openid-connect),
  [luồng Web server](https://developers.google.com/identity/protocols/oauth2/web-server),
  [chính sách OAuth 2.0](https://developers.google.com/identity/protocols/oauth2/policies),
  [xác minh thương hiệu](https://developers.google.com/identity/protocols/oauth2/production-readiness/brand-verification).
- [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html): PKCE `S256`, `state` gắn với trình duyệt, redirect URI khớp chính xác.
