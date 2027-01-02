# Product HTTP

<!-- Sinh bằng cargo xtask api-reference. -->

[Danh mục API](README.md)

## `POST /api/v1/auth/account-deletion/challenges`

Email, ràng buộc với tài khoản khi có phiên.

- `product.auth.deletion_challenges` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/deletion.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json)

## `POST /api/v1/auth/account-deletion/confirm`

Mật khẩu (kèm email khi không có phiên) hoặc proof mã email cho operation · khi đã bật cần thêm factor trong vink.product.factor.v1.DeletionRequest.

- `product.auth.deletion_confirm` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/deletion.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [auth.factor.deletion.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.deletion.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json)

## `POST /api/v1/auth/account-deletion/status`

Đọc lại bằng operation ID.

- `product.auth.deletion_status` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/deletion.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `GET /api/v1/auth/email`

Phiên Product đang hoạt động.

- `product.auth.email` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `verified_email_is_private_and_no_store`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `DELETE /api/v1/auth/google`

Origin Product, hủy lượt đang chờ ngay cả khi tắt cờ hoặc chưa có cookie phiên; không gỡ liên kết Google.

- `product.auth.google_cancel` · auth · NEW · [mã nguồn](../../services/vink-app/src/http/auth/google.rs)
- Bộ lọc test: `http::auth::google::tests::`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/auth/google/callback`

Điều hướng GET từ Google ngoài negotiate (chặn HEAD), cookie __Host-vink_google; luôn 303 /me?google=..., no-store, no-referrer · khi cần bước hai giữ next và trả google=second_factor_required.

- `product.auth.google_callback` · auth · NEW · [mã nguồn](../../services/vink-app/src/http/auth/google.rs)
- Bộ lọc test: `http::auth::google::tests::`

## `POST /api/v1/auth/google/link/complete`

Khách, Origin Product, cookie __Host-vink_google và __Host-vink_google_confirm cùng mã 6 số; no-store, no-referrer · 202 vink.product.factor.v1.Required khi cần bước hai.

- `product.auth.google_link_complete` · auth · NEW · [mã nguồn](../../services/vink-app/src/http/auth/google.rs)
- Bộ lọc test: `http::auth::google::tests::`
- Fixture: [auth.factor.required.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.required.json), [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.google_already_linked.json](../../services/vink-app/contracts/http/v1/fixtures/error.google_already_linked.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.account_disabled.json](../../services/vink-app/contracts/http/v1/fixtures/error.account_disabled.json), [error.principal_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.principal_suspended.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/google/start`

Khách, Origin Product, VINK_AUTH_GOOGLE và VINK_AUTH_SIGN_IN bật, capability Google sẵn sàng; no-store, no-referrer.

- `product.auth.google_start` · auth · NEW · [mã nguồn](../../services/vink-app/src/http/auth/google.rs)
- Bộ lọc test: `http::auth::google::tests::`
- Fixture: [auth.google.start.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.google.start.request.json), [auth.google.start.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.google.start.response.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/login`

Email hoặc tên đăng nhập cũ (đúng một) cùng mật khẩu, cửa đăng nhập mở · 202 vink.product.factor.v1.Required khi cần bước hai.

- `product.auth.login` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `password_login_paths_keep_product_guard`
- Fixture: [auth.factor.required.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.required.json), [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.login.request.email.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.account_disabled.json](../../services/vink-app/contracts/http/v1/fixtures/error.account_disabled.json)

## `POST /api/v1/auth/password/login`

Email hoặc tên đăng nhập cũ (đúng một) cùng mật khẩu, cửa đăng nhập mở. Tương thích bundle Web cũ trong cửa sổ rollback (#824) · 202 second_factor_required khi cần bước hai.

- `product.auth.password_login_compat` · auth · DEPRECATE · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `password_login_paths_keep_product_guard`
- Fixture: [auth.factor.required.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.required.json), [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.login.request.email.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.email.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.account_disabled.json](../../services/vink-app/contracts/http/v1/fixtures/error.account_disabled.json)

## `POST /api/v1/auth/password/register`

Chưa đăng nhập, cookie phiên đăng ký 30 phút (hoặc cookie thử thách đăng ký cũ); tên đăng nhập là tùy chọn.

- `product.auth.password_register` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.register.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.json), [auth.register.request.password_only.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.password_only.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.username_taken.json](../../services/vink-app/contracts/http/v1/fixtures/error.username_taken.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.registration_session_expired.json](../../services/vink-app/contracts/http/v1/fixtures/error.registration_session_expired.json), [error.email_already_registered.json](../../services/vink-app/contracts/http/v1/fixtures/error.email_already_registered.json)

## `POST /api/v1/auth/password/register/challenges`

Chưa đăng nhập, địa chỉ email.

- `product.auth.registration_challenge` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json)

## `DELETE /api/v1/auth/password/register/session`

Hủy phiên đăng ký 30 phút hiện tại khi đổi email, xóa cookie sau xác nhận.

- `product.auth.registration_session_revoke` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/password/register/verify`

Chưa đăng nhập, cookie thử thách đăng ký và mã 6 số.

- `product.auth.registration_verify` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [auth.registration.verified.json](../../services/vink-app/contracts/http/v1/fixtures/auth.registration.verified.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.email_already_registered.json](../../services/vink-app/contracts/http/v1/fixtures/error.email_already_registered.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json)

## `POST /api/v1/auth/password/reset/challenges`

Địa chỉ email (chỉ mở trong fixture khôi phục).

- `product.auth.reset_challenges` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/recovery.rs)
- Bộ lọc test: `recovery_routes_fail_closed_and_bind_the_operation_to_the_browser_context`
- Fixture: [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json)

## `POST /api/v1/auth/password/reset/complete`

Cookie reset, mã và operation (chỉ mở trong fixture khôi phục).

- `product.auth.reset_complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/recovery.rs)
- Bộ lọc test: `recovery_routes_fail_closed_and_bind_the_operation_to_the_browser_context`
- Fixture: [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json)

## `GET /api/v1/auth/password/reset/status`

Cookie reset và cặp request/operation (chỉ mở trong fixture khôi phục).

- `product.auth.reset_status` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/recovery.rs)
- Bộ lọc test: `recovery_routes_fail_closed_and_bind_the_operation_to_the_browser_context`
- Fixture: [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json)

## `POST /api/v1/auth/principal`

Tài khoản đã xác thực, kiểm standing và liên kết hiện hành.

- `product.auth.principal` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.principal.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.principal.request.json), [auth.principal.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.principal.response.json), [error.principal_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.principal_suspended.json)

## `POST /api/v1/auth/register`

Chưa đăng nhập, cookie phiên đăng ký 30 phút (hoặc cookie thử thách đăng ký cũ); tên đăng nhập là tùy chọn.

- `product.auth.register` · auth · DEPRECATE · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.register.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.json), [auth.register.request.password_only.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.password_only.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.username_taken.json](../../services/vink-app/contracts/http/v1/fixtures/error.username_taken.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.registration_session_expired.json](../../services/vink-app/contracts/http/v1/fixtures/error.registration_session_expired.json), [error.email_already_registered.json](../../services/vink-app/contracts/http/v1/fixtures/error.email_already_registered.json)

## `DELETE /api/v1/auth/session`

Thu hồi phiên được trình, xóa cookie sau xác nhận.

- `product.auth.logout` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `logout_clears_the_cookie_only_after_identity_revoked`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/auth/session`

Khách hoặc phiên Product. Quyền Works/Comments trong account, cùng lượt đọc, no-store.

- `product.auth.session` · auth · EXTEND · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [auth.session.active_account.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active_account.json), [auth.session.active_account_notifications.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active_account_notifications.json), [auth.session.anonymous.google_available.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.anonymous.google_available.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/auth/session/account`

Phiên thành viên hoặc token bot còn hiệu lực. Bot chỉ nhận hạn token đang gọi và hạn mức chung của bot cùng thông tin hồ sơ. no-store.

- `product.auth.account` · auth · EXTEND · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.session.account.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.account.json), [auth.session.account.bot.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.account.bot.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.principal_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.principal_suspended.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/sign-in/challenges`

Địa chỉ email, cửa đăng nhập mở.

- `product.auth.start` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.challenge.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.request.json), [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json)

## `POST /api/v1/auth/sign-in/complete`

Cookie challenge và mã email · 202 vink.product.factor.v1.Required khi cần bước hai.

- `product.auth.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.factor.required.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.required.json), [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `GET /api/v1/auth/two-factor`

Trạng thái, số mã còn lại, loại bằng chứng và cờ thiết lập · cookie Product, từ chối Origin lạ.

- `product.auth.two_factor.status` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.factor.status.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.status.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/two-factor/disable`

Tắt sau hai bằng chứng · Origin, cookie Product.

- `product.auth.two_factor.disable` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.factor.management.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.management.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.already_used.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_used.json)

## `GET /api/v1/auth/two-factor/recovery`

Xem mốc chờ bằng phiên hoặc lượt chờ Product · từ chối Origin lạ, giới hạn theo mạng.

- `product.auth.two_factor.recovery.status` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors/recovery.rs)
- Bộ lọc test: `recovery_routes_refuse_untrusted_or_unavailable_proofs`
- Fixture: [auth.recovery.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.active.json), [auth.recovery.absent.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.absent.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/auth/two-factor/recovery-codes/regenerate`

Thay bộ mã sau hai bằng chứng · Origin, cookie Product.

- `product.auth.two_factor.regenerate` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.factor.management.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.management.json), [auth.factor.codes.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.codes.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.already_used.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_used.json)

## `POST /api/v1/auth/two-factor/recovery/cancel`

Hủy bằng phiên Product hoặc khóa từ phần fragment · 204 · Origin, giới hạn theo mạng.

- `product.auth.two_factor.recovery.cancel` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors/recovery.rs)
- Bộ lọc test: `recovery_routes_refuse_untrusted_or_unavailable_proofs`
- Fixture: [auth.recovery.cancel.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.cancel.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/auth/two-factor/recovery/challenges`

Gửi mã về email đã xác minh, cần lượt chờ Product và kiểm ghế · Origin, giới hạn theo mạng.

- `product.auth.two_factor.recovery.challenge` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors/recovery.rs)
- Bộ lọc test: `recovery_routes_refuse_untrusted_or_unavailable_proofs`
- Fixture: [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/auth/two-factor/recovery/complete`

Xác minh lại trong tuần thứ hai, kiểm ghế, thu hồi mọi phiên · 204 · Origin, giới hạn theo mạng.

- `product.auth.two_factor.recovery.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors/recovery.rs)
- Bộ lọc test: `recovery_routes_refuse_untrusted_or_unavailable_proofs`
- Fixture: [auth.recovery.proof.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.proof.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/auth/two-factor/recovery/requests`

Bắt đầu 7 ngày chờ, cần mã email gắn lượt chờ và kiểm ghế · Origin, giới hạn theo mạng.

- `product.auth.two_factor.recovery.request` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors/recovery.rs)
- Bộ lọc test: `recovery_routes_refuse_untrusted_or_unavailable_proofs`
- Fixture: [auth.recovery.proof.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.proof.json), [auth.recovery.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.recovery.active.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `DELETE /api/v1/auth/two-factor/setup`

Hủy thiết lập của phiên hiện tại · Origin, cookie Product.

- `product.auth.two_factor.cancel_setup` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `POST /api/v1/auth/two-factor/setup`

Bắt đầu hoặc đổi ứng dụng, cần cờ mở và xác minh · Origin, cookie Product.

- `product.auth.two_factor.setup` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.factor.enroll.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.enroll.json), [auth.factor.management.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.management.json), [auth.factor.email.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.email.json), [auth.factor.setup.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.setup.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.already_used.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_used.json)

## `POST /api/v1/auth/two-factor/setup/confirm`

Xác nhận mã đầu tiên, cấp bộ mã khi bật, 204 khi đổi · Origin, cookie Product.

- `product.auth.two_factor.confirm` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [auth.factor.codes.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.codes.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `DELETE /api/v1/auth/two-factor/sign-in`

Bỏ lượt chờ đăng nhập · Origin, cookie chờ.

- `product.auth.two_factor.cancel` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `outcomes_fail_closed_and_only_terminal_decisions_clear_the_cookie`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/auth/two-factor/sign-in/complete`

Hoàn tất bằng mã ứng dụng hoặc dự phòng · Origin, cookie chờ.

- `product.auth.two_factor.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `outcomes_fail_closed_and_only_terminal_decisions_clear_the_cookie`
- Fixture: [auth.factor.proof.json](../../services/vink-app/contracts/http/v1/fixtures/auth.factor.proof.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json), [error.already_used.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_used.json), [error.principal_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.principal_suspended.json)

## `POST /api/v1/auth/two-factor/verification/challenges`

Gửi mã xác nhận khi chưa có mật khẩu · Origin, cookie Product.

- `product.auth.two_factor.verification` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/factors.rs)
- Bộ lọc test: `management_is_private_origin_bound_and_flag_only_gates_setup`
- Fixture: [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.forbidden.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.authority_not_configured.json](../../services/vink-app/contracts/http/v1/fixtures/error.authority_not_configured.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json)

## `GET /api/v1/authors`

Đọc công khai, no-store.

- `product.author_discovery.search` · author_discovery · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/author_discovery.rs)
- Bộ lọc test: `http::contract::tests::author_search_uses_the_public_reference_contract`
- Fixture: [authors.search.json](../../services/vink-app/contracts/http/v1/fixtures/authors.search.json)

## `GET /api/v1/authors/{handle}/collections`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.author_list` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/collections/{collection_id}`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.public_detail` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [collections.public-page.json](../../services/vink-app/contracts/http/v1/fixtures/collections.public-page.json)

## `GET /api/v1/me/collections`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.owner_list` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/me/collections`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.create` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/me/collections/{collection_id}`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.owner_detail` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/me/collections/{collection_id}/commands`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.change` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/works/{work_id}/collections`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.related` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/works/{work_id}/collections/{collection_id}/context`

Quyền theo thao tác tuyển tập; ghi qua Origin Product.

- `product.collections.context` · collections · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/collections.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/works`

Đọc công khai theo quyền xuất bản hiện hành. Cờ author.is_moderator tùy chọn theo bổ nhiệm còn hiệu lực.

- `product.discovery.list_works` · discovery · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::contract::tests::taxonomy::discovery_reads_match_fixtures`
- Fixture: [works.list.json](../../services/vink-app/contracts/http/v1/fixtures/works.list.json), [works.search.json](../../services/vink-app/contracts/http/v1/fixtures/works.search.json), [works.search.children.json](../../services/vink-app/contracts/http/v1/fixtures/works.search.children.json), [works.search.unmatched.json](../../services/vink-app/contracts/http/v1/fixtures/works.search.unmatched.json), [author.attribution.json](../../services/vink-app/contracts/http/v1/fixtures/author.attribution.json)

## `GET /api/v1/works/{work_id}/discussion`

Khách hoặc phiên Product, no-store. Huy hiệu hiện hành của người viết tại author.is_moderator.

- `product.discussion.get_discussion` · discussion · EXTEND · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.get.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.get.json)

## `POST /api/v1/works/{work_id}/discussion/comments`

Phiên Product; ghi qua Origin Product; no-store.

- `product.discussion.submit_comment` · discussion · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.comment.submit.request.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.comment.submit.request.json), [discussion.comment.submit.response.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.comment.submit.response.json)

## `DELETE /api/v1/works/{work_id}/discussion/comments/{comment_id}`

Phiên Product; ghi qua Origin Product; no-store.

- `product.discussion.remove_comment` · discussion · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.comment.remove.response.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.comment.remove.response.json)

## `GET /api/v1/works/{work_id}/discussion/me`

Phiên Product; ghi qua Origin Product; no-store.

- `product.discussion.get_own_comments` · discussion · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.me.get.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.me.get.json), [discussion.me.ids.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.me.ids.json)

## `GET /api/v1/works/{work_id}/discussion/public`

Đọc công khai, no-store. Huy hiệu hiện hành của người viết tại author.is_moderator.

- `product.discussion.get_public_discussion` · discussion · EXTEND · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.public.get.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.public.get.json)

## `GET /api/v1/works/{work_id}/discussion/public/comments/{comment_id}`

Đọc công khai, no-store. Huy hiệu hiện hành của người viết tại author.is_moderator.

- `product.discussion.get_linked_public_comment` · discussion · EXTEND · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/works/{work_id}/discussion/public/roots/{root_id}/replies`

Đọc công khai, no-store. Huy hiệu hiện hành của người viết tại author.is_moderator.

- `product.discussion.get_public_replies` · discussion · EXTEND · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.public.replies.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.public.replies.json)

## `GET /api/v1/works/{work_id}/discussion/roots/{root_id}/replies`

Khách hoặc phiên Product, no-store. Huy hiệu hiện hành của người viết tại author.is_moderator.

- `product.discussion.get_replies` · discussion · EXTEND · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.replies.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.replies.json)

## `PUT /api/v1/works/{work_id}/discussion/settings`

Phiên Product; ghi qua Origin Product; no-store.

- `product.discussion.set_settings` · discussion · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [discussion.settings.request.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.settings.request.json), [discussion.settings.response.json](../../services/vink-app/contracts/http/v1/fixtures/discussion.settings.response.json)

## `GET /api/v1/author/works`

Phiên tác giả hoặc token bot. Chỉ bot nhận publication.review_level hiệu lực của mỗi tác phẩm. no-store.

- `product.drafts.list_author_works` · drafts · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.works.page.json](../../services/vink-app/contracts/http/v1/fixtures/author.works.page.json), [author.works.views.json](../../services/vink-app/contracts/http/v1/fixtures/author.works.views.json), [author.works.views-not-started.json](../../services/vink-app/contracts/http/v1/fixtures/author.works.views-not-started.json)

## `GET /api/v1/drafts`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.drafts.list_drafts` · drafts · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [drafts.list.json](../../services/vink-app/contracts/http/v1/fixtures/drafts.list.json), [drafts.page.json](../../services/vink-app/contracts/http/v1/fixtures/drafts.page.json)

## `POST /api/v1/drafts`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.drafts.create_draft` · drafts · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [draft.create.request.json](../../services/vink-app/contracts/http/v1/fixtures/draft.create.request.json), [draft.get.json](../../services/vink-app/contracts/http/v1/fixtures/draft.get.json)

## `GET /api/v1/drafts/{work_id}`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.drafts.get_draft` · drafts · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [draft.get.json](../../services/vink-app/contracts/http/v1/fixtures/draft.get.json), [draft.get.images.json](../../services/vink-app/contracts/http/v1/fixtures/draft.get.images.json)

## `PUT /api/v1/drafts/{work_id}`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.drafts.save_draft` · drafts · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [draft.save.request.json](../../services/vink-app/contracts/http/v1/fixtures/draft.save.request.json), [draft.save.response.json](../../services/vink-app/contracts/http/v1/fixtures/draft.save.response.json), [draft.save.images.response.json](../../services/vink-app/contracts/http/v1/fixtures/draft.save.images.response.json), [error.image_reference_unusable.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_reference_unusable.json)

## `POST /api/v1/drafts/{work_id}/images`

Phiên tác giả của nháp đã lưu; ghi qua Origin Product; private, no-store. Trả 404 khi VINK_MEDIA_UPLOADS chưa bật (mặc định).

- `product.drafts.reserve_image` · drafts · KEEP · [mã nguồn](../../services/vink-app/src/http/work_images.rs)
- Bộ lọc test: `http::work_images::tests::`
- Fixture: [draft.image.reserve.request.json](../../services/vink-app/contracts/http/v1/fixtures/draft.image.reserve.request.json), [draft.image.awaiting.json](../../services/vink-app/contracts/http/v1/fixtures/draft.image.awaiting.json), [draft.image.ready.json](../../services/vink-app/contracts/http/v1/fixtures/draft.image.ready.json), [error.image_quota_exceeded.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_quota_exceeded.json), [error.image_key_reused.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_key_reused.json)

## `GET /api/v1/drafts/{work_id}/images/{asset_id}/content`

Phiên tác giả của nháp đang giữ liên kết tới ảnh; kiểm quyền trước cả 304; private, no-store. Trả 404 khi VINK_MEDIA_ROOT chưa đặt (mặc định).

- `product.drafts.read_image` · drafts · KEEP · [mã nguồn](../../services/vink-app/src/http/work_images.rs)
- Bộ lọc test: `http::work_images::tests::`
- Fixture: [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `PUT /api/v1/drafts/{work_id}/images/{asset_id}/content`

Như giữ chỗ, thêm lượt giữ chỗ còn hạn. Kiểm quyền trước khi đọc byte và kiểm lại khi xác nhận.

- `product.drafts.receive_image` · drafts · KEEP · [mã nguồn](../../services/vink-app/src/http/work_images.rs)
- Bộ lọc test: `http::work_images::tests::`
- Fixture: [draft.image.ready.json](../../services/vink-app/contracts/http/v1/fixtures/draft.image.ready.json), [error.image_type_unsupported.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_type_unsupported.json), [error.image_too_large.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_too_large.json), [error.image_unreadable.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_unreadable.json), [error.image_content_mismatch.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_content_mismatch.json), [error.image_upload_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_upload_closed.json), [error.image_upload_busy.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_upload_busy.json), [error.image_upload_timeout.json](../../services/vink-app/contracts/http/v1/fixtures/error.image_upload_timeout.json)
- Body là byte thô `image/jpeg`, `image/png`, `image/webp`, tối đa 12582912 byte. Kết quả và lỗi vẫn theo `Accept`.

## `PUT /api/v1/works/{work_id}/discussion/comments/{comment_id}/endorsement/me`

Phiên Product; ghi qua Origin Product; no-store.

- `product.endorsement.set_comment_endorsement` · endorsement · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [endorsement.comment.put.request.json](../../services/vink-app/contracts/http/v1/fixtures/endorsement.comment.put.request.json), [endorsement.comment.put.response.json](../../services/vink-app/contracts/http/v1/fixtures/endorsement.comment.put.response.json)

## `PUT /api/v1/works/{work_id}/endorsement/me`

Phiên Product; ghi qua Origin Product; no-store.

- `product.endorsement.set_work_endorsement` · endorsement · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [endorsement.work.put.request.json](../../services/vink-app/contracts/http/v1/fixtures/endorsement.work.put.request.json), [endorsement.work.put.response.json](../../services/vink-app/contracts/http/v1/fixtures/endorsement.work.put.response.json)

## `GET /api/v1/works/{work_id}/endorsements`

Đọc công khai, no-store.

- `product.endorsement.get_endorsement_summaries` · endorsement · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [endorsements.get.json](../../services/vink-app/contracts/http/v1/fixtures/endorsements.get.json)

## `GET /api/v1/works/{work_id}/endorsements/me`

Phiên Product; ghi qua Origin Product; no-store.

- `product.endorsement.get_own_endorsements` · endorsement · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [endorsements.me.get.json](../../services/vink-app/contracts/http/v1/fixtures/endorsements.me.get.json)

## `GET /api/v1/me/following-feed`

Phiên Product với private, no-store. Trả 404 khi tắt VINK_FOLLOWING_FEED. Cờ author.is_moderator tùy chọn theo bổ nhiệm còn hiệu lực trong works và retained.

- `product.feed.following_feed` · feed · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/feed.rs)
- Bộ lọc test: `http::feed::tests::`
- Fixture: [following-feed.page.json](../../services/vink-app/contracts/http/v1/fixtures/following-feed.page.json), [following-feed.checked.json](../../services/vink-app/contracts/http/v1/fixtures/following-feed.checked.json), [following-feed.restart.json](../../services/vink-app/contracts/http/v1/fixtures/following-feed.restart.json)

## `GET /api/v1/authors/{name}/followers`

Đọc danh sách công khai theo thiết lập của tác giả.

- `product.follow.public_followers` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.list.public.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.public.json)

## `GET /api/v1/authors/{name}/following`

Đọc danh sách công khai theo thiết lập của tác giả.

- `product.follow.public_following` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.list.public.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.public.json)

## `GET /api/v1/authors/{name}/relationship/me`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.viewer_relationship` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.me.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.me.json)

## `PUT /api/v1/authors/{name}/relationship/me`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.set_follow` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.set.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.set.json), [author.follow.receipt.json](../../services/vink-app/contracts/http/v1/fixtures/author.follow.receipt.json), [error.follow_key_reused.json](../../services/vink-app/contracts/http/v1/fixtures/error.follow_key_reused.json), [error.follow_version_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.follow_version_conflict.json), [error.self_follow.json](../../services/vink-app/contracts/http/v1/fixtures/error.self_follow.json)

## `GET /api/v1/me/follows/membership`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.membership` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.follow.membership.json](../../services/vink-app/contracts/http/v1/fixtures/author.follow.membership.json)

## `GET /api/v1/me/follows/receipts/{command_id}`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.receipt` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.follow.receipt.json](../../services/vink-app/contracts/http/v1/fixtures/author.follow.receipt.json)

## `GET /api/v1/me/relationships/followers`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.own_followers` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.list.own.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.own.json)

## `GET /api/v1/me/relationships/following`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.follow.own_following` · follow · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/follow.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [author.relationship.list.own.json](../../services/vink-app/contracts/http/v1/fixtures/author.relationship.list.own.json)

## `GET /api/v1/me/handle`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.handle.own` · handle · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/handle.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/me/handle`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.handle.write` · handle · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/handle.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/me/handle/receipts/{id}`

Tài khoản Product; ghi qua Origin Product; no-store.

- `product.handle.receipt` · handle · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/handle.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /health/live`

Probe sức khỏe tiến trình HTTP.

- `product.health.live` · health · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/health.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /health/ready`

Probe sức khỏe tiến trình HTTP.

- `product.health.ready` · health · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/health.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/moderation/comments`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store.

- `product.moderation.get_moderation_queue` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/moderation/comments/{comment_id}/decisions`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store.

- `product.moderation.decide_comment` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [moderation.decision.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.request.json), [moderation.decision.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.decision.response.json)

## `POST /api/v1/moderation/comments/{comment_id}/hide`

Bổ nhiệm Moderator toàn Vink còn hiệu lực, phiên và Origin Product. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện.

- `product.moderation.hide` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [moderation.hide.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.request.json), [moderation.hide.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.hide.response.json)

## `GET /api/v1/moderation/comments/{comment_id}/post-review`

Phiên Product có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `product.moderation.comment_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [moderation.comment.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.comment.post_review.json)

## `POST /api/v1/moderation/comments/{comment_id}/restore`

Bổ nhiệm Moderator toàn Vink còn hiệu lực, phiên và Origin Product. Khôi phục đúng bản đã ẩn theo version và lý do, kể cả do người khác ẩn. Tự né khi là tác giả bài hoặc nhận xét.

- `product.moderation.restore` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [moderation.restore.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.request.json), [moderation.restore.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.restore.response.json)

## `GET /api/v1/moderation/works/cases/{case_id}`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.get_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [moderation.work_case.detail.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.work_case.detail.json)

## `POST /api/v1/moderation/works/cases/{case_id}/claim`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.claim_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/moderation/works/cases/{case_id}/conclude`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai. Bot bị đình chỉ thì mọi lần duyệt nhận 409 author_suspended, từ chối vẫn được. reason_kind tùy chọn khi từ chối, policy hoặc editorial. Chỉ bản bot đang chờ được dùng editorial, sai trả 422.

- `product.moderation.conclude_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [error.author_suspended.json](../../services/vink-app/contracts/http/v1/fixtures/error.author_suspended.json)

## `POST /api/v1/moderation/works/cases/{case_id}/escalate`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.escalate_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/moderation/works/cases/{case_id}/images/{asset_id}/content`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Chỉ ảnh gắn đúng bản gửi còn quyền đọc. Kiểm lại sau khi đọc tệp, no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.case_image` · moderation · KEEP · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `POST /api/v1/moderation/works/cases/{case_id}/note`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.add_work_moderation_case_note` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/moderation/works/cases/{case_id}/release`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.release_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/moderation/works/queue`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Lọc ca theo mức trước khi phân trang. Trả review_level và author_kind.

- `product.moderation.list_work_moderation_queue` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `GET /api/v1/moderation/works/queue/page`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Lọc ca theo mức trước khi phân trang. Trả review_level và author_kind.

- `product.moderation.list_work_moderation_page` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [moderation.works.page.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.works.page.json), [moderation.works.end.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.works.end.json)

## `GET /api/v1/moderation/works/{work_id}/post-review`

Phiên Product có quyền hậu kiểm, tự né, no-store. Chỉ trả phiên bản để gửi lại khi ghi.

- `product.moderation.work_post_review` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [moderation.work.post_review.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.work.post_review.json)

## `POST /api/v1/moderation/works/{work_id}/revisions/{revision_id}/cases`

Moderator Product được bổ nhiệm toàn Vink; Origin Product khi ghi; no-store. Ca chờ Admin trả 404 như ca không tồn tại. Chỉ được thu hồi bản đang công khai.

- `product.moderation.open_work_moderation_case` · moderation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `http::catalog_tests::`

## `POST /api/v1/moderation/works/{work_id}/unpublish`

Bổ nhiệm Moderator toàn Vink còn hiệu lực, phiên và Origin Product. Tự né, yêu cầu lý do và CAS, cùng hạn mức theo người thực hiện. Chỉ chấp nhận policy nếu gửi reason_kind, editorial trả 422.

- `product.moderation.unpublish` · moderation · NEW · [mã nguồn](../../services/vink-app/src/http/moderation.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [moderation.unpublish.request.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.request.json), [moderation.unpublish.response.json](../../services/vink-app/contracts/http/v1/fixtures/moderation.unpublish.response.json)

## `GET /api/v1/me/notifications`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.list` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json), [notifications-examples.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-examples.json)

## `GET /api/v1/me/notifications/count`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.count` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `GET /api/v1/me/notifications/decisions/comments/{comment_id}/{moderation_version}`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.comment_decision` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `GET /api/v1/me/notifications/decisions/works/{work_id}/revisions/{revision_id}/{decision_version}`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.work_decision` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `POST /api/v1/me/notifications/mark-all-read`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.mark_all_read` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `POST /api/v1/me/notifications/push/config`

Runtime fixture #938, chỉ phiên browser Product, Origin và scope cùng phiên; no-store.

- `product.notifications.push_config` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications/web_push.rs)
- Bộ lọc test: `http::contract::tests::web_push_contract::`
- Fixture: [web-push.contract.json](../../services/vink-app/contracts/http/v1/fixtures/web-push.contract.json)

## `POST /api/v1/me/notifications/push/register`

Runtime fixture #938, chỉ phiên browser Product, Origin và scope cùng phiên; no-store.

- `product.notifications.push_register` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications/web_push.rs)
- Bộ lọc test: `http::contract::tests::web_push_contract::`
- Fixture: [web-push.contract.json](../../services/vink-app/contracts/http/v1/fixtures/web-push.contract.json)

## `POST /api/v1/me/notifications/push/revoke`

Runtime fixture #938, chỉ phiên browser Product, Origin và scope cùng phiên; no-store.

- `product.notifications.push_revoke` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications/web_push.rs)
- Bộ lọc test: `http::contract::tests::web_push_contract::`
- Fixture: [web-push.contract.json](../../services/vink-app/contracts/http/v1/fixtures/web-push.contract.json)

## `PUT /api/v1/me/notifications/push/update`

Runtime fixture #938, chỉ phiên browser Product, Origin và scope cùng phiên; no-store.

- `product.notifications.push_update` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications/web_push.rs)
- Bộ lọc test: `http::contract::tests::web_push_contract::`
- Fixture: [web-push.contract.json](../../services/vink-app/contracts/http/v1/fixtures/web-push.contract.json)

## `POST /api/v1/me/notifications/read`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.read` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `POST /api/v1/me/notifications/seen`

Phiên Product; ghi qua Origin Product; no-store.

- `product.notifications.seen` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `GET /api/v1/works/{work_id}/revisions/{revision_id}/endorsers`

Đọc công khai theo quyền đọc bản xuất bản hiện hành.

- `product.notifications.endorsers` · notifications · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/notifications.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [notifications-gateway.json](../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)

## `GET /api/v1/authors/{name}`

Trang công khai; validator chỉ sau khi xác minh quyền đọc. Huy hiệu is_moderator theo bổ nhiệm toàn Vink còn hiệu lực.

- `product.profile.resolve` · profile · EXTEND · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [author.profile.current.json](../../services/vink-app/contracts/http/v1/fixtures/author.profile.current.json), [author.profile.works.json](../../services/vink-app/contracts/http/v1/fixtures/author.profile.works.json), [error.profile_gone.json](../../services/vink-app/contracts/http/v1/fixtures/error.profile_gone.json)

## `GET /api/v1/me/profile`

Phiên Product; ghi qua Origin Product; no-store. Huy hiệu is_moderator theo bổ nhiệm toàn Vink còn hiệu lực.

- `product.profile.own` · profile · EXTEND · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [author.profile.own.json](../../services/vink-app/contracts/http/v1/fixtures/author.profile.own.json)

## `PUT /api/v1/me/profile`

Phiên Product; ghi qua Origin Product; no-store. Huy hiệu is_moderator theo bổ nhiệm toàn Vink còn hiệu lực.

- `product.profile.save` · profile · EXTEND · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [profile.save.request.json](../../services/vink-app/contracts/http/v1/fixtures/profile.save.request.json), [author.profile.own.json](../../services/vink-app/contracts/http/v1/fixtures/author.profile.own.json)

## `PUT /api/v1/me/profile/avatar`

Phiên Product; ghi qua Origin Product; no-store.

- `product.profile.write_avatar` · profile · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [profile.avatar.request.json](../../services/vink-app/contracts/http/v1/fixtures/profile.avatar.request.json), [profile.avatar.receipt.json](../../services/vink-app/contracts/http/v1/fixtures/profile.avatar.receipt.json)

## `GET /api/v1/me/profile/avatar/catalogue`

Phiên Product; ghi qua Origin Product; no-store.

- `product.profile.catalogue` · profile · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [profile.avatar.catalogue.json](../../services/vink-app/contracts/http/v1/fixtures/profile.avatar.catalogue.json)

## `GET /api/v1/me/profile/avatar/receipts/{command_id}`

Phiên Product; ghi qua Origin Product; no-store.

- `product.profile.receipt` · profile · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/profile.rs)
- Bộ lọc test: `http::contract::tests::profile_and_avatar_match_provider_fixtures`
- Fixture: [profile.avatar.receipt.json](../../services/vink-app/contracts/http/v1/fixtures/profile.avatar.receipt.json)

## `POST /api/v1/works/{work_id}/delete`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.delete` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.delete.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.request.json), [publication.delete.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.response.json), [publication.delete.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.response.replayed.json)

## `GET /api/v1/works/{work_id}/publication`

Khách. Kiểm khả năng đọc trước ETag. Cờ author.is_moderator tùy chọn theo bổ nhiệm còn hiệu lực trên bản công khai.

- `product.publication.public` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `public_responses_match_fixtures`
- Fixture: [publication.get.json](../../services/vink-app/contracts/http/v1/fixtures/publication.get.json), [publication.children.json](../../services/vink-app/contracts/http/v1/fixtures/publication.children.json)

## `POST /api/v1/works/{work_id}/publication/request-public`

Tác giả đang hoạt động, kiểm phiên bản và command_key. Chỉ bot phải gửi review_level (moderator hoặc admin), mỗi ngày Việt Nam tối đa một tác phẩm mới và hai bản đang chờ cùng lúc.

- `product.publication.request_public` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.request_public.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.request.json), [publication.request_public.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.json), [publication.request_public.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.replayed.json), [error.publication_key_reused.json](../../services/vink-app/contracts/http/v1/fixtures/error.publication_key_reused.json), [error.revision_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.revision_rejected.json), [error.review_level_requires_new_revision.json](../../services/vink-app/contracts/http/v1/fixtures/error.review_level_requires_new_revision.json), [error.generation_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.generation_conflict.json), [error.unknown_revision.json](../../services/vink-app/contracts/http/v1/fixtures/error.unknown_revision.json), [error.work_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.work_unavailable.json), [error.submission_validation_failed.json](../../services/vink-app/contracts/http/v1/fixtures/error.submission_validation_failed.json), [error.images_not_reviewable.json](../../services/vink-app/contracts/http/v1/fixtures/error.images_not_reviewable.json), [publication.request_public.bot.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.bot.request.json), [publication.request_public.bot.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.bot.response.json), [error.review_level_required.json](../../services/vink-app/contracts/http/v1/fixtures/error.review_level_required.json), [error.bot_images_forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.bot_images_forbidden.json), [error.bot_daily_submission_limit.json](../../services/vink-app/contracts/http/v1/fixtures/error.bot_daily_submission_limit.json), [error.bot_pending_submission_limit.json](../../services/vink-app/contracts/http/v1/fixtures/error.bot_pending_submission_limit.json)

## `GET /api/v1/works/{work_id}/publication/review`

Chỉ tác giả của tác phẩm. Bot không thấy hồ sơ người duyệt và không được phản đối. reason_kind là policy hoặc editorial nếu đã phân loại.

- `product.publication.review` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `publication_review_matches_fixture`
- Fixture: [publication.review.json](../../services/vink-app/contracts/http/v1/fixtures/publication.review.json)

## `POST /api/v1/works/{work_id}/publication/set-private`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.set_private` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.set_private.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.request.json), [publication.set_private.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.response.json)

## `GET /api/v1/works/{work_id}/publication/state`

Chỉ tác giả của tác phẩm. Bot nhận review_level hiệu lực của tác phẩm và can_appeal=false. reason_kind có mặt khi đã phân loại lý do từ chối.

- `product.publication.state` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `author_state_messages_match_fixtures`
- Fixture: [publication.state.private.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.private.json), [publication.state.public_r1_pending_r2.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_r1_pending_r2.json), [publication.state.public_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_rejected.json)

## `POST /api/v1/works/{work_id}/publication/submit`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.submit` · publication · DEPRECATE · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.request_public.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.request.json), [publication.request_public.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.json), [publication.request_public.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.replayed.json), [error.revision_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.revision_rejected.json)

## `GET /api/v1/works/{work_id}/reader`

Khách. Kiểm khả năng đọc trước ETag. Cờ author.is_moderator tùy chọn theo bổ nhiệm còn hiệu lực trên bản công khai.

- `product.publication.reader` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `public_responses_match_fixtures`
- Fixture: [reader.hidden.json](../../services/vink-app/contracts/http/v1/fixtures/reader.hidden.json), [reader.images.json](../../services/vink-app/contracts/http/v1/fixtures/reader.images.json)

## `GET /api/v1/works/{work_id}/reader/{revision_id}/images/{asset_id}/content`

Khách. Chỉ ảnh gắn với bản đang công khai. Kiểm lại trước HEAD, 304 và sau khi đọc tệp. private, no-store.

- `product.publication.reader_image` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/work_images.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `GET /api/v1/works/{work_id}/revisions/{revision_id}`

Chỉ tác giả của tác phẩm đang hoạt động, bản đã gửi duyệt.

- `product.publication.submitted_revision` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `submitted_revision_matches_fixture`
- Fixture: [publication.submitted_revision.json](../../services/vink-app/contracts/http/v1/fixtures/publication.submitted_revision.json)

## `GET /api/v1/works/{work_id}/revisions/{revision_id}/images/{asset_id}/content`

Chỉ tác giả của tác phẩm đang hoạt động, bản đã gửi duyệt. Chỉ ảnh gắn đúng bản gửi còn quyền đọc. Kiểm lại sau khi đọc tệp, no-store.

- `product.publication.submitted_image` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/work_images.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
- Kết quả là byte thô `image/webp`. `Accept` chỉ chọn cách ghi lỗi.

## `POST /api/v1/works/{work_id}/snapshots`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.capture` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [snapshot.capture.request.json](../../services/vink-app/contracts/http/v1/fixtures/snapshot.capture.request.json), [snapshot.capture.response.json](../../services/vink-app/contracts/http/v1/fixtures/snapshot.capture.response.json), [error.snapshot_draft_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.snapshot_draft_conflict.json), [error.snapshot_metadata_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.snapshot_metadata_conflict.json), [error.submission_validation_failed.json](../../services/vink-app/contracts/http/v1/fixtures/error.submission_validation_failed.json), [error.images_not_reviewable.json](../../services/vink-app/contracts/http/v1/fixtures/error.images_not_reviewable.json), [error.bot_images_forbidden.json](../../services/vink-app/contracts/http/v1/fixtures/error.bot_images_forbidden.json)

## `GET /api/v1/works/{work}/appeals`

Chỉ tác giả của tác phẩm.

- `product.publication.own_appeals` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `POST /api/v1/works/{work}/revisions/{revision}/appeals`

Tác giả, quyết định bị từ chối còn đủ điều kiện. Bot bị từ chối với 403.

- `product.publication.file_appeal` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [appeal.open.json](../../services/vink-app/contracts/http/v1/fixtures/appeal.open.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `GET /api/v1/me/recent-reads`

Phiên Product trùng principal dự kiến, Origin Product khi ghi, private, no-store.

- `product.recent_reads.list` · recent_reads · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [recent-reads.json](../../services/vink-app/contracts/http/v1/fixtures/recent-reads.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `POST /api/v1/me/recent-reads`

Phiên Product trùng principal dự kiến, Origin Product khi ghi, private, no-store.

- `product.recent_reads.record` · recent_reads · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [record-read.json](../../services/vink-app/contracts/http/v1/fixtures/record-read.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `GET /api/v1/moderation/reports`

Moderator toàn Vink còn hiệu lực, chỉ báo cáo nội dung còn mở và đủ điều kiện tự né.

- `product.reports.queue` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Fixture: [reports.product.page.json](../../services/vink-app/contracts/http/v1/fixtures/reports.product.page.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `GET /api/v1/moderation/reports/{report_id}`

Quyền hàng chờ Product. Chỉ metadata báo cáo.

- `product.reports.detail` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_queues_isolate_staff_and_enforce_recusal`
- Fixture: [reports.product.detail.json](../../services/vink-app/contracts/http/v1/fixtures/reports.product.detail.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `POST /api/v1/moderation/reports/{report_id}/resolve`

Quyền hàng chờ Product và Origin Product, xét lại tại commit.

- `product.reports.resolve` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_resolution_checks_revocation_expiry_and_exact_moderation_action`
- Fixture: [reports.resolve.request.json](../../services/vink-app/contracts/http/v1/fixtures/reports.resolve.request.json), [reports.resolve.response.json](../../services/vink-app/contracts/http/v1/fixtures/reports.resolve.response.json), [error.report_version_stale.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_version_stale.json), [error.report_decision_mismatch.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_decision_mismatch.json), [error.report_content_changed_ineligible.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_content_changed_ineligible.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json)

## `POST /api/v1/reports`

OP-05 A. Thành viên có phiên Product, standing Active, Origin Product và giới hạn theo tài khoản/mạng.

- `product.reports.submit` · reports · NEW · [mã nguồn](../../services/vink-app/src/http/reports.rs)
- Bộ lọc test: `reports_intake_is_private_idempotent_and_rate_limited`
- Fixture: [reports.submit.work.json](../../services/vink-app/contracts/http/v1/fixtures/reports.submit.work.json), [reports.submit.comment.json](../../services/vink-app/contracts/http/v1/fixtures/reports.submit.comment.json), [reports.submit.feedback.json](../../services/vink-app/contracts/http/v1/fixtures/reports.submit.feedback.json), [reports.receipt.json](../../services/vink-app/contracts/http/v1/fixtures/reports.receipt.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json), [error.not_found.json](../../services/vink-app/contracts/http/v1/fixtures/error.not_found.json), [error.reports_rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.reports_rate_limited.json), [error.report_key_reused.json](../../services/vink-app/contracts/http/v1/fixtures/error.report_key_reused.json)

## `GET /api/v1/reputation/authors/{handle}`

Đọc công khai, no-store; trả 503 disabled khi tắt VINK_REPUTATION_READS.

- `product.reputation.score` · reputation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/reputation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [reputation-score.json](../../services/vink-app/contracts/http/v1/fixtures/reputation-score.json), [reputation-growth.json](../../services/vink-app/contracts/http/v1/fixtures/reputation-growth.json), [reputation-rating.json](../../services/vink-app/contracts/http/v1/fixtures/reputation-rating.json)

## `GET /api/v1/reputation/boards/{board}/{calendar}`

Đọc công khai, no-store; trả 503 disabled khi tắt VINK_REPUTATION_READS.

- `product.reputation.board_page` · reputation · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/reputation.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [reputation-growth.json](../../services/vink-app/contracts/http/v1/fixtures/reputation-growth.json), [reputation-rating.json](../../services/vink-app/contracts/http/v1/fixtures/reputation-rating.json)

## `GET /api/v1/me/saved-works`

Phiên Product; ghi qua Origin Product; private, no-store.

- `product.saved_works.list` · saved_works · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [saved-works.page.json](../../services/vink-app/contracts/http/v1/fixtures/saved-works.page.json)

## `DELETE /api/v1/me/saved-works/{work_id}`

Phiên Product; ghi qua Origin Product; private, no-store.

- `product.saved_works.set_delete` · saved_works · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [saved-work.state.json](../../services/vink-app/contracts/http/v1/fixtures/saved-work.state.json), [error.saved-work-conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.saved-work-conflict.json), [error.saved-works-limit.json](../../services/vink-app/contracts/http/v1/fixtures/error.saved-works-limit.json)

## `GET /api/v1/me/saved-works/{work_id}`

Phiên Product; ghi qua Origin Product; private, no-store.

- `product.saved_works.state` · saved_works · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [saved-work.state.json](../../services/vink-app/contracts/http/v1/fixtures/saved-work.state.json)

## `PUT /api/v1/me/saved-works/{work_id}`

Phiên Product; ghi qua Origin Product; private, no-store.

- `product.saved_works.set_put` · saved_works · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/saved_works.rs)
- Bộ lọc test: `http::saved_works::tests::`
- Fixture: [saved-work.state.json](../../services/vink-app/contracts/http/v1/fixtures/saved-work.state.json), [error.saved-work-conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.saved-work-conflict.json), [error.saved-works-limit.json](../../services/vink-app/contracts/http/v1/fixtures/error.saved-works-limit.json)

## `GET /api/v1/sketches`

Công khai, tối đa 6 bài, private, no-cache, kiểm lại trước 304, lỗi no-store.

- `product.sketches.list` · sketches · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/sketches.rs)
- Bộ lọc test: `http::sketches::`
- Fixture: [sketches.list.json](../../services/vink-app/contracts/http/v1/fixtures/sketches.list.json)

## `GET /api/v1/sketches/{id}`

Công khai, chỉ bản đang đăng, private, no-cache, kiểm lại trước 304, lỗi no-store.

- `product.sketches.detail` · sketches · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/sketches.rs)
- Bộ lọc test: `http::sketches::`
- Fixture: [sketches.detail.json](../../services/vink-app/contracts/http/v1/fixtures/sketches.detail.json)

## `GET /api/v1/drafts/{work_id}/tags`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.tags.get_draft_tags` · tags · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [draft.tags.get.json](../../services/vink-app/contracts/http/v1/fixtures/draft.tags.get.json)

## `PUT /api/v1/drafts/{work_id}/tags`

Phiên tác giả; ghi qua Origin Product; no-store.

- `product.tags.save_draft_tags` · tags · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [draft.tags.put.request.json](../../services/vink-app/contracts/http/v1/fixtures/draft.tags.put.request.json), [draft.tags.put.response.json](../../services/vink-app/contracts/http/v1/fixtures/draft.tags.put.response.json)

## `GET /api/v1/tags`

Đọc catalog công khai, no-store.

- `product.tags.list_tags` · tags · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [tags.list.json](../../services/vink-app/contracts/http/v1/fixtures/tags.list.json), [tags.list.children.json](../../services/vink-app/contracts/http/v1/fixtures/tags.list.children.json)

## `GET /api/v1/tags/slugs/{slug}`

Đọc catalog công khai, no-store.

- `product.tags.resolve_tag` · tags · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [tag.resolve.child.json](../../services/vink-app/contracts/http/v1/fixtures/tag.resolve.child.json), [tag.resolve.redirect.json](../../services/vink-app/contracts/http/v1/fixtures/tag.resolve.redirect.json), [tag.resolve.retired.json](../../services/vink-app/contracts/http/v1/fixtures/tag.resolve.retired.json)

## `GET /api/v1/tags/suggestions`

Đọc catalog công khai, no-store.

- `product.tags.suggest_tags` · tags · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
- Fixture: [tags.suggestions.json](../../services/vink-app/contracts/http/v1/fixtures/tags.suggestions.json)

## `GET /api/v1/internal/taxonomy`

Chỉ môi trường scratch với taxonomy playground bật; tài khoản Product.

- `product.taxonomy_playground.fixtures` · taxonomy_playground · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/taxonomy_playground.rs)
- Bộ lọc test: `http::catalog_tests::`
- Điều kiện mount: `taxonomy_playground`

## `GET /api/v1/internal/taxonomy/{revision}`

Chỉ môi trường scratch với taxonomy playground bật; tài khoản Product.

- `product.taxonomy_playground.snapshot` · taxonomy_playground · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/taxonomy_playground.rs)
- Bộ lọc test: `http::catalog_tests::`
- Điều kiện mount: `taxonomy_playground`

## `POST /api/v1/internal/taxonomy/{revision}`

Chỉ môi trường scratch với taxonomy playground bật; tài khoản Product.

- `product.taxonomy_playground.run` · taxonomy_playground · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/taxonomy_playground.rs)
- Bộ lọc test: `http::catalog_tests::`
- Điều kiện mount: `taxonomy_playground`

## `POST /api/v1/internal/taxonomy/{revision}/override`

Chỉ môi trường scratch với taxonomy playground bật; tài khoản Product.

- `product.taxonomy_playground.change` · taxonomy_playground · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/taxonomy_playground.rs)
- Bộ lọc test: `http::catalog_tests::`
- Điều kiện mount: `taxonomy_playground`

## `POST /api/v1/works/{work_id}/views`

Tác phẩm đang công khai, Origin Product, no-store.

- `product.work_views.record_work_view` · work_views · DOCUMENT · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `http::catalog_tests::`
