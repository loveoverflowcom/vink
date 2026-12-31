# Vink Identity private contract v1 (draft)

**Owner:** `vink-identity` ([src/contract.rs](../../../src/contract.rs), [src/http.rs](../../../src/http.rs)).
**Status:** implemented private contract, subject to the configured native methods and the D-05
production gate in the App. The only consumer is the App's
client ([services/vink-app/src/identity/client.rs](../../../../vink-app/src/identity/client.rs)), which keeps its own
representation, decodes these fixtures in its tests and does not import this crate. It also
checks that the socket is served by `VINK_IDENTITY_SERVER_UID` before sending anything.

Without configuration the provider has no authority and answers every verification with
`authority_not_configured`. The D-05/S-03 spike ([ADR](../../../../../docs/domains/accounts/authentication-authority.md))
introduced native accounts proven by a one-time email code and opaque server-side sessions.
The native authority now supports `email-code`, `password` or `native` (both methods). Mail delivery
uses the Resend HTTPS API or a local outbox. D-05 remains Provisional. The
`verify.authenticated.json`/`verify.rejected.json` fixtures come from a labelled unit-test authority
(`authority: "test-fixture"`) that is not compiled into the binary; the email-code fixtures below are
produced by the real types with fixed values.

## Transport and caller

HTTP/1.1 with dual JSON / Protobuf (`application/protobuf`, `application/json`) bodies on the
Unix socket `VINK_IDENTITY_SOCKET`; there is no TCP listener.
- **Content negotiation (`#887` / PR 02):** Both codecs carry identical canonical contracts defined in
  [identity.proto](proto/vink/identity/rpc/v1/identity.proto). Callers set `Content-Type` and
  `Accept`; missing `Accept` or `Content-Type` defaults to JSON for backward compatibility with older
  callers, while `application/protobuf` yields `application/protobuf` responses and `ErrorEnvelope`
  errors (`Vary: Accept`). Unsupported `Accept` returns `406 not_acceptable` and unsupported or
  duplicate `Content-Type` returns `415 unsupported_media_type`.
- **Consumer default & rollback:** `vink-app` checks `VINK_IDENTITY_SERVER_UID` before sending any
  credential (`SO_PEERCRED`) and defaults to `application/protobuf`; setting
  `VINK_IDENTITY_RPC_CODEC=json` switches requests back to `application/json`.
The caller is the OS user of the connecting process (`SO_PEERCRED`/`getpeereid`), which must equal
`VINK_IDENTITY_CALLER_UID`. Without that setting every contract call is refused. Headers such as
`x-user-id`, `x-vink-principal`, `x-forwarded-for` or `authorization` are never read; a browser
never reaches this socket and nothing it sends can name a caller or a subject.
Golden JSON and `.pb` fixtures live together in [fixtures](fixtures/).

## Bước hai ở Identity (#1467)

RPC riêng, `Cache-Control: no-store`. App #1468 đã đọc kết quả, mặc định tắt thiết lập. Mật khẩu Product/Staff, mã email, Google và hoàn tất
liên kết Google có thể trả `200 second_factor_required` sau bước một. Kết quả gồm `challenge`,
`methods` (`totp`, `recovery_code`), `purpose` và `expires_at` RFC3339. Chưa có phiên hay liên kết mới.
Lượt chờ sống 5 phút, tối đa đến hạn Google. Staff đã bật dùng lượt này thay cho mã email.
Bản Protobuf dùng `PendingFactorResponse.second_factor_required` ở tag 4 trên cùng các route.
Đọc trường này trước khi diễn giải kết quả cũ. Decoder cũ thấy thiếu outcome và phải từ chối.

`POST /identity/v1/second-factor` nhận `FactorRequest`, trả `FactorResponse`. Trường `factor` có `method` và
`code`. Mã dự phòng chấp nhận hoa, thường, gạch và khoảng trắng. Các thao tác quản lý cần `credential` Product.
Bằng chứng bước một để quản lý là `password` hoặc, nếu chưa có mật khẩu, `challenge` và `code` từ email cùng phiên.

| `operation` | Dữ liệu bổ sung | `outcome` khi thành công |
| --- | --- | --- |
| `status` | — | `status` gồm `enabled_at`, `remaining`, `has_password` |
| `email_challenge` | Chỉ khi chưa có mật khẩu | `challenge` gồm handle và hạn |
| `begin`, `rotate` | Bước một. Khi đổi cần thêm `factor` hiện tại | `setup` gồm `key` Base32 một lần và hạn 30 phút |
| `confirm` | `code` từ khóa mới, cùng phiên | `codes` gồm 10 `recovery_codes` một lần khi bật, `completed` khi đổi |
| `cancel_setup` | Cùng phiên | `completed` |
| `disable`, `regenerate` | Bước một và `factor` hiện tại | `completed` khi tắt, `codes` thay toàn bộ mã khi tạo lại |
| `complete` | `challenge` và `factor`. Chỉ gửi thêm credential Staff gốc khi xác thực lại | `authenticated` gồm subject, phiên, mốc xác thực, `factors` và `remaining` |
| `cancel` | `challenge` của lượt chờ đăng nhập | `completed` |

Kết quả `already_used` không cấp phiên. Mã sai dùng lỗi `invalid_code`. Đóng lượt khi sai 5 lần
(`challenge_closed`), chặn sau 10 lần sai trong 15 phút trên tài khoản (`rate_limited`). Lỗi phụ thuộc trả 503.
Khi quản lý, xóa tài khoản hoặc đổi email bằng mã email, `factor` bị từ chối không tiêu mã email. Gửi lại cùng
`challenge` và `code` với `factor` khác tới khi mã email hết hạn. Mã email chỉ bị tiêu khi cả hai cùng đúng.
`remaining` cho phép App nhắc khi còn 1–3 mã và khi hết. Không ghi lại body. Sau khi mất phản hồi chứa bộ mã,
phải xác minh và tạo lại. Không có thao tác đọc khóa đang hoạt động hay đọc lại mã.

`FactorVerificationResponse` giữ các tag xác minh, thêm `session.second_factor` ở tag 4 của `FactorSessionFacts`.
Chỉ trả trường mới cho `totp` và `recovery_code`. Phản hồi Staff bằng email giữ nguyên.
`FactorDeletionRequest` giữ hai nhánh cũ, thêm `factor` ở tag 3. `EmailChangeCompleteRequest` thêm `factor`
ở tag 4 và chỉ nhận `totp` khi đã bật. Xem các cặp JSON và Protobuf `factor.*` trong [fixtures](fixtures/).

## Xóa tài khoản

Dành cho App đã xác thực bằng peer UID. Các path riêng dưới `/identity/v1/account-deletion`.

- `POST /challenges` nhận email và subject UUID dự kiến nếu có phiên. Phát mã một lần theo purpose
  `delete_account`, khác sign-in. Mã gắn với địa chỉ đang xác minh và account lúc phát.
- `POST /confirm` nhận `method` (`password` hoặc `email_code`), `operation_id` UUID và
  `expected` UUID tùy chọn. Password gửi `password`; có `expected` thì không cần định danh khác,
  không có thì kèm đúng một trong `email` hoặc `username` (`422 invalid_identifier` nếu sai). Email gửi private handle/mã. Khi đã bật TOTP, cả hai cần thêm `factor` ứng dụng hoặc dự phòng.
  Thành công trả `account_id`, `operation_id`, `accepted_at` RFC3339; credential đã được thu hồi.
  `422` sai proof, `409 challenge_closed` hết hạn/đã dùng, `429` quá hạn mức.
- `GET /pending?after=<operation_id>` duyệt tối đa 32 biên nhận chưa xử lý theo mỗi lượt. `POST /status` nhận `operation_id`, trả biên nhận
  hoặc JSON null. `POST /finish` nhận `operation_id`, App gọi sau khi các hiệu ứng bền đã hoàn tất;
  retry trả 204.

Identity giữ hàng rào và biên nhận sau khi hoàn tất. Web không gọi trực tiếp socket và không
nhận `account_id`. [Vòng đời](../../../../../docs/domains/accounts/account-deletion.md).

## Operations

| Request | Success | Errors |
| --- | --- | --- |
| `GET /identity/v1/capabilities` | `200` [not configured](fixtures/capabilities.not_configured.json), [email-code](fixtures/capabilities.email_code.json), [password](fixtures/capabilities.password.json) or [both](fixtures/capabilities.native.json) | `401` |
| `POST /identity/v1/verify-credential` with [verify.request.json](fixtures/verify.request.json) | `200` [authenticated](fixtures/verify.authenticated.json) or [rejected](fixtures/verify.rejected.json); email-code adds [session facts](fixtures/verify.authenticated.session.json) or a [reason](fixtures/verify.rejected.revoked.json); [staff request](fixtures/verify.request.staff.json) → [staff facts](fixtures/verify.authenticated.staff.json) or [wrong purpose](fixtures/verify.rejected.wrong_purpose.json); [automation request](fixtures/verify.request.automation.json) → [token facts](fixtures/verify.authenticated.automation.json) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/sign-in/challenges` with [request](fixtures/sign_in.challenge.request.json) | `202` [challenge.issued.json](fixtures/challenge.issued.json) | `401`, `400`, `413`, `422 invalid_email`, `429 rate_limited`, `501`, `503` |
| `POST /identity/v1/sign-in/complete` with [request](fixtures/sign_in.complete.request.json) | `200` [authenticated](fixtures/sign_in.authenticated.json), `registration_required` (with 30-min `registration_token` + `expires_at` + `email` when password registration is enabled and the proven mailbox has no account yet) or [rejected](fixtures/sign_in.rejected.json); [staff second factor](fixtures/sign_in.complete.request.staff.json) → [staff session with both factors](fixtures/sign_in.authenticated.staff.json) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/sessions/revoke` with [Product request](fixtures/session.revoke.request.json) or [Staff request](fixtures/session.revoke.request.staff.json) | `200` [session.revoked.json](fixtures/session.revoked.json) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/email-change/challenges` with [request](fixtures/email_change.challenge.request.json) | `202` [challenge.issued.json](fixtures/challenge.issued.json) | as sign-in, plus `403 credential_rejected`, `409 address_unavailable` |
| `POST /identity/v1/email-change/complete` with [request](fixtures/email_change.complete.request.json) | `200` [changed](fixtures/email_change.changed.json) or [rejected](fixtures/email_change.rejected.json) | `401`, `400`, `413`, `403 credential_rejected`, `501`, `503` |
| `POST /identity/v1/password/register/challenges` with `{email}` | `202` [challenge issued](fixtures/challenge.issued.json) | `401`, `422 invalid_email`, `429`, `501`, `503` |
| `POST /identity/v1/password/register/verify` with `{challenge, code}` | `200` `verified` (`registration_token`, `expires_at`, `email`) or `rejected` (`invalid_code`, `challenge_closed`, `email_already_registered`) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/password/register/revoke` with `{registration_token}` | `200 {revoked: bool}` | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/password/register` with `{registration_token, password, username?, email?}` ([password only](fixtures/password.register.request.password_only.json), or legacy [request](fixtures/password.register.request.json)) | `200` [authenticated](fixtures/password.register.authenticated.json) or [rejected](fixtures/password.register.rejected.username_taken.json) (`username_taken`, `registration_session_expired`, `email_already_registered`) | `401`, `400`, `413`, `422 invalid_email`, `422 invalid_code`, `422 invalid_username`, `422 invalid_password`, `409 challenge_closed`, `429 rate_limited`, `501`, `503` |
| `POST /identity/v1/email/verified` with `{credential}` | `200 {session_id, verified_email}` for the current session | `403`, `501`, `503` |
| `POST /identity/v1/password/staff-reauthentication` [Staff credential + password](fixtures/password.staff_reauthentication.json), optional matching legacy username or email | `200` [second factor](fixtures/password.sign_in.second_factor.staff.json) or [invalid credentials](fixtures/password.sign_in.rejected.invalid_credentials.json), never a session. Complete with the same `staff_credential` on `sign-in/complete`. A newer code for that session closes the previous one. | `403 credential_rejected`, `400`, `413`, `422`, `429`, `501`, `503` |
| `POST /identity/v1/password/sign-in` with [email](fixtures/password.sign_in.request.email.json) or [retired username](fixtures/password.sign_in.request.json) | `200` [authenticated](fixtures/password.sign_in.authenticated.json) or [rejected](fixtures/password.sign_in.rejected.invalid_credentials.json); [staff request](fixtures/password.sign_in.request.staff.json) → [second factor required](fixtures/password.sign_in.second_factor.staff.json) (no session) | `401`, `400`, `413`, [`422 invalid_identifier`](fixtures/error.invalid_identifier.json), `429 rate_limited`, `501`, `503` |
| `POST /identity/v1/google/start` with `{}` | `200` [authorize_url + handle + expires_at](fixtures/google.start.response.json) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/google/complete` with [request](fixtures/google.complete.request.code.json) or `{handle, state, error}` | `200` [authenticated](fixtures/google.complete.authenticated.json), [confirm_required](fixtures/google.complete.confirm_required.json) (exact `expires_at = min(challenge, sign_in)`) or [rejected](fixtures/google.complete.rejected.cancelled.json) | `401`, `400`, `413`, `429 rate_limited`, `501`, `503` |
| `POST /identity/v1/google/link/complete` with [request](fixtures/google.link.complete.request.json) | `200` `authenticated` or [rejected](fixtures/google.link.complete.rejected.already_linked.json) | `401`, `400`, `413`, `501`, `503` |
| `POST /identity/v1/google/cancel` with [request](fixtures/google.cancel.request.json) | `200` [cancelled](fixtures/google.cancel.response.json) (stays open even when Google flag is off; no account facts) | `401`, `400`, `413`, `501`, `503` |

The email-code operations require email-code. Password sign-in requires password. Password registration requires both methods. The registration challenge uses the distinct `register_password` purpose (6 digits, 10 minutes, 5 attempts). In the 3-stage flow (`VDR-AUTH-REGISTRATION-FLOW@r3`, `PRODUCT_CONFIRMED`; `username` is optional since #1357 and leaves with #1360), `/password/register/verify` verifies and immediately consumes the OTP, checks whether the proven mailbox already belongs to an account (`email_already_registered` after ownership proof, never before), and for a new email issues a 256-bit `vink_r1_` registration session token stored server-side as a domain-separated SHA-256 hash with a fixed 30-minute absolute lifetime (no sliding renewal). `/password/register` then validates credentials and atomically creates the subject, email, password, consumes the registration session and issues the login session in one PostgreSQL transaction; an optional normalized email must match the proof or the caller gets `registration_session_expired`, a username collision rolls back without consuming the registration session, and `/password/register/revoke` explicitly revokes the registration session when the user changes email. A named password check (sign-in, including ordinary Staff login, or legacy account deletion) names an account with exactly one of `email` and `username`; both or neither is `422 invalid_identifier` and counts nothing. Staff reauthentication selects the account from the live Staff session. An optional legacy identifier constrains that account. Its password checks share the same account budget. A malformed or unknown value, an account without a password and a wrong password all give the same `rejected` answer after one Argon2id check. Checks are counted per account, whichever identifier was typed: 10 per 15 minutes, reserved before the hash runs, then `429 rate_limited`. On `native` deployments where password auth is enabled, `/sign-in/complete` for a new email does not auto-provision a passwordless account; instead it consumes the OTP and returns `registration_required` with a 30-minute registration token so the user completes Stage 3. Existing OTP-only accounts continue signing in normally.

`credential` is an opaque string (1–4096 bytes) that an end user presented to the caller, for
example a token issued by the future authority. Unknown request fields are rejected: a caller cannot
supply `subject` or any other claim.

`authenticated` is an **authentication fact**: `subject.authority` + `subject.id` (stable within
that authority; never an email or pen name) and `authenticated_at` (RFC 3339, UTC: when the person
proved control of the mailbox). It grants no Vink permission: mapping a subject to a Vink principal,
suspension and every role belong to the App. `rejected` means the authority checked the credential
and does not accept it; the optional `reason` (`unknown`, `expired`, `revoked`, `account_disabled`, `wrong_purpose`)
is informational and every value means "no authenticated subject".

### Email-code authority (spike)

- **Subject.** `authority: "vink-identity"`, `id` = the account UUID. It never changes when the
  address changes and is never reused; a freed address that is proven again creates a new account.
- **Challenges.** `sign-in/challenges` does not read accounts: the answer and the mail are the same
  for a new or existing address (no enumeration through this operation). At most 3 codes per
  address per 15 minutes (any purpose except the Staff second factor, which allows 10 per account;
  `429`). A code is 6 digits, valid 10 minutes, 5 wrong
  attempts close the challenge. `challenge` is `vink_c1.<id>.<secret>`; the database keeps only
  `SHA-256(domain, secret, code)`, so the handle must stay with the client that asked (the App puts
  it in an HttpOnly cookie) and is useless without the mailed code, and vice versa.
- **Completion.** `rejected.reason`: `invalid_code` (another attempt allowed), `challenge_closed`
  (expired, used, out of attempts, unknown or not a handle: ask for a new code), `account_disabled`
  (the code is spent, no session). On success the account for the address is found or created —
  exactly one under concurrent first sign-ins — and a session is issued in the same transaction.
  `session.credential` (`vink_s1_…`, 256 random bits) appears **only** in this answer; the provider
  stores its SHA-256 and the caller hands it to the client without logging or keeping it.
- **Sessions.** Absolute lifetime 30 days, no sliding renewal. `verify-credential` checks the
  credential on every call (revocation is effective on the next call). `sessions/revoke` is
  idempotent logout (`revoked: false` when nothing active matched).
- **Delivery (D-05 production path).** `202` means the challenge and its delivery intent are
  committed together; the code is mailed afterwards by the provider's worker (at least once,
  bounded retries; a used or expired code is never sent). `202` is not proof of delivery, and the
  answer is the same whether the relay is up or down.
- **Email change.** Requires a valid session and mails the code to the *new* address. On success the
  account keeps its subject and every *other* session is revoked. The account’s
  *own* current address is `409`. An address *another* account has verified answers `202` like a
  free one but no code is mailed (so the operation cannot probe who is registered); completing it
  would be `rejected.address_unavailable`, as when an address is taken meanwhile. An account may
  start 3 changes per hour.
- **Disable.** Only the operator command `vink-identity account disable|enable <subject>` changes it
  (no contract operation). Disabling revokes every session in the same transaction; re-enabling
  never restores them.

- New passwords (registration and reset) follow `O-12@r5`. The raw UTF-8 field is at most 4096 bytes and NFKC normalization precedes the 10–128 code point check, common/trivial password rejection and Argon2id hash. Sign-in skips the common-password check and preserves compatibility with pre-normalization 10–128 byte hashes.

### Session purpose (#744)

Every session has an immutable `purpose`, fixed at issuance: `product` (the default) or `staff`
(platform administration). [Phiên Product và Staff](../../../../../docs/domains/accounts/staff-session.md)
owns the policy; this section is the wire.

- `verify-credential`, `sign-in/complete`, `password/sign-in` and `sessions/revoke` accept an optional `purpose`.
  Absent or `null` means `product`, so every pre-#744 caller keeps its meaning. Any other value is
  `400 malformed_request`, including explicit JSON `null`. The provider never infers a purpose from the caller.
- Issued sessions and email-code verification echo `session.purpose`. A caller that asked for
  `staff` must require the echo `staff`; a provider that does not echo it predates #744 and must be
  treated as unavailable, never as a Product answer.
- `verify-credential` with a credential of the other purpose is `rejected` with
  `reason: wrong_purpose`. Product credentials are `vink_s1_…`, Staff credentials `vink_t1_…`, and
  each purpose hashes with its own domain, so a pre-#744 verifier cannot accept a Staff credential
  even after a data restore.
- **Staff needs two factors (#747 Q14).** `password/sign-in` with `purpose: staff` (both native
  methods required) verifies the password with the Product throttle, then mails a code to the
  account's verified address and answers `second_factor_required` with the `challenge` handle; it
  never issues a session. `sign-in/complete` with `purpose: staff` accepts only such a
  `staff_sign_in` challenge, bound to the account, its password version and its address
  generation: a reset, an address change or a disable in between closes it (the code is spent).
  An email-code `sign_in` challenge never completes a Staff session and a `staff_sign_in` one never
  completes a Product session (`challenge_closed`, nothing spent). The Staff answer names
  `factors: ["password", "email_code"]`; a caller that needs two factors requires it, so a provider
  that predates #747 is treated as unavailable and its session revoked. Staff sessions last eight
  hours (Product thirty days); `authenticated_at` of a verified Staff session is its sign-in time.
  Staff sign-in never provisions an account.
- `email/verified`, email change and registration are Product-only.
- Logout revokes only an active credential of the requested purpose. A credential from the other
  surface returns `revoked: false`; the same rule covers replacement of a previous session.
- Account-wide revocations (disable, password reset, email change) close sessions of both purposes.
  `vink-identity sessions revoke staff` (operator, no contract operation) revokes every open Staff
  session with `revoked_reason = purpose_retired` and leaves Product sessions alone.

### Automation tokens (#1279)

A program, not a person, presents an automation token. It is not a session and has no contract
operation other than verification: an operator creates the subject, issues, lists and revokes
tokens with `vink-identity automation …` ([service guide](../../../README.md)).

- `verify-credential` with `purpose: "automation"` (Protobuf `SESSION_PURPOSE_AUTOMATION`) answers
  `subject.authority: "vink-automation"`, `subject.id` = the automation subject, `session.id` = the
  token ID, `session.expires_at` = that token's expiry, `session.purpose: "automation"` and
  `authenticated_at` = when the token was issued. It is never evidence of a recent human sign-in.
- The token is `vink_a1_…`: 256 random bits, its own hash domain, stored only as SHA-256. Nothing
  is trimmed, so a value with extra whitespace is `unknown`.
- A token asked for as `product` or `staff`, and a session credential asked for as `automation`,
  are `wrong_purpose` before storage is read.
- `rejected.reason` is `expired`, `revoked`, `account_disabled` (the subject is disabled) or
  `unknown`; each takes effect on the next call. Lifetime is 30 days unless the operator asks for
  1–90; no renewal. A subject holds at most two active tokens.
- `sign-in/complete`, `password/sign-in` and `sessions/revoke` refuse `automation` with
  `400 malformed_request`. An Identity older than #1279 refuses it the same way on
  `verify-credential`; a caller treats that as unavailable, never as an authenticated answer, and
  requires the `automation` echo, the token ID and the expiry.

## Errors

Body: `{"error":{"code":"...","message":"..."}}` ([fixtures](fixtures/)). Messages are fixed
strings and never quote request content. Consumers branch on `code`.

| Status | `code` | Meaning for the consumer |
| --- | --- | --- |
| 401 | `caller_unauthenticated` | This process is not the configured caller (or none is configured); fix deployment |
| 400 | `malformed_request` | Body is not valid JSON for the operation, a field is missing/empty/too long or unknown |
| 413 | `payload_too_large` | Body over the operation's byte limit |
| 404 | `unsupported_version` | Path names a contract version other than `v1` (shown only to the caller) |
| 404 | `not_found` | No such v1 operation |
| 405 | `method_not_allowed` | Wrong method for the operation |
| 501 | `authority_not_configured` | No authority exists; nothing was verified. Treat as "no authenticated user", not as an outage |
| 503 | `dependency_unavailable` | The authority or its storage could not answer; nothing was decided. Treat as unavailable, never as rejected |
| 503 | `deadline_exceeded` | The call, including body upload, exceeded its deadline. A write may have committed |
| 422 | `invalid_email` | Email-code only: not a mailbox address (`local@domain.tld`, ≤ 254 bytes) |
| 429 | `rate_limited` | A challenge ceiling or password sign-in throttle refused this attempt |
| 403 | `credential_rejected` | Authenticated operation. The presenting session is inactive |
| 403 | `account_disabled` | Authenticated operation. The Identity account is disabled |
| 409 | `address_unavailable` | Email change to the account's own address |

Verification has no durable effect, so a consumer may retry `503` answers with its own deadline;
it must never turn a `503` or `501` into an authenticated principal.

## Limits and compatibility

- The request head is due within 2 s of connecting. The body limit is 8 KiB, or 32 KiB for
  requests carrying a password so the 4096-byte field fits after JSON escaping. The credential
  limit is 4096 bytes. Server deadlines include upload time and are 2 s for reads and 5 s for writes. A
  consumer should use a shorter client timeout (the App: 1.5 s and 4.5 s) and map its own timeout
  like `503`. A timeout after the provider committed is an uncertain outcome: a session issued but
  never delivered cannot be presented by anyone and expires; the consumed code needs a new one.
- A malformed path under `/identity/` is `not_found`; every answer under it uses the error envelope.
- #607 is a coordinated breaking cutover within v1. Stop old writers and deploy the matching Identity and App binaries together. See [the cutover procedure](../../../../../docs/domains/accounts/authentication-operations.md).
- The version is the path segment. Within `v1` the provider may add response fields and new
  operations; consumers must ignore unknown response fields. Removing or renaming a field, changing
  a code's meaning or accepting new request fields needs `v2`, served side by side until consumers move.
- The optional request field `purpose` (#744) was added within v1 as a deliberate, fail-closed
  exception to "accepting new request fields needs `v2`": absent keeps the old meaning, so old
  callers are unaffected; a new caller sends it only for `staff`, and an old provider refuses it
  (`400`), which the caller treats as unavailable. The new reason `wrong_purpose` means "no
  authenticated subject" like every other reason. #747 removed the `no_account` rejection with the
  email-only Staff sign-in; `second_factor_required` and `factors` are additive response members
  that a Product caller never receives.
- The email-code operations, the `capabilities.operations` fields, `verify` `session`/`reason`
  and the four new error codes were **added within v1** under the rules above: no field was
  removed or renamed, no existing code changed meaning, and every new request type rejects
  unknown fields. A consumer that ignores unknown response fields (the App does) is unaffected.
- Health endpoints (`/health/live`, `/health/ready`) are operational, not part of this versioned
  contract; readiness reports `checks.database`, `checks.schema`, `checks.role` (`restricted` is
  required: a role that can change schema or roles is `privileged`), `checks.callers`, `authority`,
  `mail_transport` (`local_outbox` or `not_configured`) and
  `production_authentication: "not_implemented"`.

## Redaction

Session credentials, codes, challenge handles, addresses, usernames and passwords are redacted
from `Debug` and logs. Responses carry the session credential only at issuance and the challenge
handle only at challenge issuance. Parse errors are discarded. Logs record refusals and
issued sessions by session id and subject. Database URLs never appear in configuration errors.

### Password recovery qualification

The product server keeps these private operations closed (`501 authority_not_configured`). An explicitly constructed fixture with both native methods serves three POST operations under `/identity/v1/password/reset` using the normal peer-UID contract and deadlines.

- `challenges` takes `{email, previous?}` and returns the existing private `202 {challenge, expires_at}` shape.
- `complete` takes `{challenge, code, password, operation_id}`. It returns an empty 204 after commit. Invalid password/code returns 422, closed proof returns 409.
- `status` takes `{challenge, operation_id}` and returns a JSON boolean for the same live handle, or 409 for a lost/expired context. It performs no credential or session write.

### Tra thành viên Staff bằng email

`POST /identity/v1/staff/members/by-email` nhận `{credential,email}` trên Unix socket của App.
App kiểm ghế trước khi gọi và đọc lại ghế cùng snapshot trả kết quả. Identity xác minh credential
Staff và chỉ trả subject của email đã xác minh trùng khớp, hoặc `null`. Cookie Product bị từ chối.
[Fixture subject](fixtures/staff.member.subject.json).

`POST /identity/v1/staff/members/emails` nhận `{credential,subject_ids}` (1–100 subject, tối đa 16 KiB) trên
Unix socket của App. Identity xác minh credential Staff và trả `{items: [{subject_id,status,verified_email?}]}`
theo lô bằng một truy vấn duy nhất, phân biệt `verified` / `absent` / `deleted`. `verified_email`
chỉ xuất hiện khi `status = "verified"`. Lô rỗng hoặc quá 100 trả 400. Phiên sai mục đích hoặc hết hạn trả 403 `credential_rejected`. Tài khoản Staff bị khóa trả 403 `account_disabled`.
[Fixture response](fixtures/staff.members.emails.response.json).

## Tài khoản mới theo ngày Việt Nam (#1034)

`GET /identity/v1/statistics/accounts-created?from=2026-12-01&until=2026-12-04`
dùng socket và UID của App như các phép đọc v1, với hạn 2 giây và `no-store`.
Hai ngày ISO bắt buộc tạo khoảng nửa mở từ `from` đến trước `until`, dài 1–90 ngày.
Sai UID trả 401, sai khoảng trả 400. Lỗi phụ thuộc và quá hạn dùng lỗi v1.

[JSON](fixtures/accounts_created.json) và [Protobuf](fixtures/accounts_created.pb)
trả đúng một cặp ngày và số cho từng ngày tăng dần, kể cả ngày có 0 đăng ký.
Một truy vấn đếm các hàng đã commit theo `accounts.created_at` ở `Asia/Ho_Chi_Minh`,
kể cả khi tài khoản về sau bị vô hiệu hóa hoặc xóa. Không gửi định danh, phiên hay
quyền Staff. App từ chối cửa sổ thiếu ngày, sai thứ tự hoặc thiếu số.

## Khôi phục bước hai (#1470)

`POST /identity/v1/second-factor/recovery` dùng UID App đã cấu hình, JSON hoặc
`FactorRecoveryRequest` và `FactorRecoveryResponse`. Chỉ App kiểm ghế. Không có thao tác cấp phiên.
`inspect` nhận `pending`, trả `subject_id` sau khi kiểm lượt chờ. `challenge`, `request` và
`complete` bắt buộc cùng chủ thể và lượt chờ. Hai thao tác cuối cần thêm `challenge` và `code`.
`request` dùng `origin` từ cấu hình của App để tạo liên kết hủy. Trạng thái `active` mang
`ready_at` và `expires_at` theo RFC 3339. `status` nhận phiên hoặc lượt chờ và có thể trả
`absent`. `cancel` nhận phiên hoặc khóa từ fragment. `invalidate` chỉ nhận UUID chủ thể do
App xác định, đóng cả mã email đang chờ. Xem [catalog](catalog.toml) và [mẫu](fixtures/factor.recovery.request.json).
