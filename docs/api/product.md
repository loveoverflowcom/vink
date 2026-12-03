# Product HTTP

<!-- Sinh bằng cargo xtask api-reference. -->

[Phạm vi pilot](README.md)

## `POST /api/v1/auth/account-deletion/challenges`

Email, ràng buộc với tài khoản khi có phiên.

- `product.auth.deletion_challenges` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/deletion.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json)

## `POST /api/v1/auth/account-deletion/confirm`

Mật khẩu hoặc proof mã email cho operation.

- `product.auth.deletion_confirm` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth/deletion.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json)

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

## `POST /api/v1/auth/login`

Tên đăng nhập và mật khẩu, cửa đăng nhập mở.

- `product.auth.login` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.account_disabled.json](../../services/vink-app/contracts/http/v1/fixtures/error.account_disabled.json)

## `POST /api/v1/auth/password/login`

Tên đăng nhập và mật khẩu, cửa đăng nhập mở.

- `product.auth.password_login` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.login.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.login.request.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.invalid_credentials.json](../../services/vink-app/contracts/http/v1/fixtures/error.invalid_credentials.json), [error.account_disabled.json](../../services/vink-app/contracts/http/v1/fixtures/error.account_disabled.json)

## `POST /api/v1/auth/password/register`

Chưa đăng nhập, cookie xác minh đăng ký và mã email.

- `product.auth.password_register` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.register.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.username_taken.json](../../services/vink-app/contracts/http/v1/fixtures/error.username_taken.json)

## `POST /api/v1/auth/password/register/challenges`

Chưa đăng nhập, địa chỉ email.

- `product.auth.registration_challenge` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json)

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

Chưa đăng nhập, cookie xác minh đăng ký và mã email.

- `product.auth.register` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.register.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.register.request.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.already_signed_in.json](../../services/vink-app/contracts/http/v1/fixtures/error.already_signed_in.json), [error.username_taken.json](../../services/vink-app/contracts/http/v1/fixtures/error.username_taken.json)

## `DELETE /api/v1/auth/session`

Thu hồi phiên được trình, xóa cookie sau xác nhận.

- `product.auth.logout` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `logout_clears_the_cookie_only_after_identity_revoked`
- Fixture: [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/auth/session`

Khách hoặc phiên Product.

- `product.auth.session` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [auth.session.active_account.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active_account.json), [auth.session.active_account_notifications.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active_account_notifications.json), [error.dependency_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.dependency_unavailable.json)

## `GET /api/v1/auth/session/account`

Principal Product đang hoạt động.

- `product.auth.account` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.session.account.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.account.json), [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `POST /api/v1/auth/sign-in/challenges`

Địa chỉ email, cửa đăng nhập mở.

- `product.auth.start` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.challenge.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.request.json), [auth.challenge.response.json](../../services/vink-app/contracts/http/v1/fixtures/auth.challenge.response.json), [error.rate_limited.json](../../services/vink-app/contracts/http/v1/fixtures/error.rate_limited.json)

## `POST /api/v1/auth/sign-in/complete`

Cookie challenge và mã email.

- `product.auth.complete` · auth · KEEP · [mã nguồn](../../services/vink-app/src/http/auth.rs)
- Bộ lọc test: `sign_in_keeps_secrets_in_host_cookies_and_never_grants_by_itself`
- Fixture: [auth.complete.request.json](../../services/vink-app/contracts/http/v1/fixtures/auth.complete.request.json), [auth.session.active.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.active.json), [auth.session.needs_principal.json](../../services/vink-app/contracts/http/v1/fixtures/auth.session.needs_principal.json), [error.code_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.code_rejected.json), [error.challenge_closed.json](../../services/vink-app/contracts/http/v1/fixtures/error.challenge_closed.json)

## `POST /api/v1/works/{work_id}/delete`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.delete` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.delete.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.request.json), [publication.delete.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.response.json), [publication.delete.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.delete.response.replayed.json)

## `GET /api/v1/works/{work_id}/publication`

Khách, kiểm trạng thái xuất bản và khả năng đọc hiện tại.

- `product.publication.public` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `public_responses_match_fixtures`
- Fixture: [publication.get.json](../../services/vink-app/contracts/http/v1/fixtures/publication.get.json), [publication.children.json](../../services/vink-app/contracts/http/v1/fixtures/publication.children.json)

## `GET /api/v1/works/{work_id}/publication/me`

Chỉ tác giả của tác phẩm.

- `product.publication.me` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `author_state_messages_match_fixtures`
- Fixture: [publication.state.private.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.private.json), [publication.state.public_r1_pending_r2.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_r1_pending_r2.json), [publication.state.public_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_rejected.json)

## `POST /api/v1/works/{work_id}/publication/private`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.private` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.set_private.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.request.json), [publication.set_private.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.response.json)

## `POST /api/v1/works/{work_id}/publication/request-public`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.request_public` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.request_public.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.request.json), [publication.request_public.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.json), [publication.request_public.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.replayed.json), [error.publication_key_reused.json](../../services/vink-app/contracts/http/v1/fixtures/error.publication_key_reused.json), [error.revision_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.revision_rejected.json), [error.generation_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.generation_conflict.json), [error.unknown_revision.json](../../services/vink-app/contracts/http/v1/fixtures/error.unknown_revision.json), [error.work_unavailable.json](../../services/vink-app/contracts/http/v1/fixtures/error.work_unavailable.json), [error.submission_validation_failed.json](../../services/vink-app/contracts/http/v1/fixtures/error.submission_validation_failed.json)

## `GET /api/v1/works/{work_id}/publication/review`

Chỉ tác giả của tác phẩm.

- `product.publication.review` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `publication_review_matches_fixture`
- Fixture: [publication.review.json](../../services/vink-app/contracts/http/v1/fixtures/publication.review.json)

## `POST /api/v1/works/{work_id}/publication/set-private`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.set_private` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.set_private.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.request.json), [publication.set_private.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.set_private.response.json)

## `GET /api/v1/works/{work_id}/publication/state`

Chỉ tác giả của tác phẩm.

- `product.publication.state` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `author_state_messages_match_fixtures`
- Fixture: [publication.state.private.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.private.json), [publication.state.public_r1_pending_r2.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_r1_pending_r2.json), [publication.state.public_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/publication.state.public_rejected.json)

## `POST /api/v1/works/{work_id}/publication/submit`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.submit` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [publication.request_public.request.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.request.json), [publication.request_public.response.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.json), [publication.request_public.response.replayed.json](../../services/vink-app/contracts/http/v1/fixtures/publication.request_public.response.replayed.json), [error.revision_rejected.json](../../services/vink-app/contracts/http/v1/fixtures/error.revision_rejected.json)

## `GET /api/v1/works/{work_id}/reader`

Khách, kiểm trạng thái xuất bản và khả năng đọc hiện tại.

- `product.publication.reader` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `public_responses_match_fixtures`
- Fixture: [reader.hidden.json](../../services/vink-app/contracts/http/v1/fixtures/reader.hidden.json)

## `POST /api/v1/works/{work_id}/snapshots`

Tác giả đang hoạt động, kiểm phiên bản và command_key.

- `product.publication.capture` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/api.rs)
- Bộ lọc test: `contract::tests::author_publication::command_messages_match_fixtures`
- Fixture: [snapshot.capture.request.json](../../services/vink-app/contracts/http/v1/fixtures/snapshot.capture.request.json), [snapshot.capture.response.json](../../services/vink-app/contracts/http/v1/fixtures/snapshot.capture.response.json), [error.snapshot_draft_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.snapshot_draft_conflict.json), [error.snapshot_metadata_conflict.json](../../services/vink-app/contracts/http/v1/fixtures/error.snapshot_metadata_conflict.json), [error.submission_validation_failed.json](../../services/vink-app/contracts/http/v1/fixtures/error.submission_validation_failed.json)

## `GET /api/v1/works/{work}/appeals`

Chỉ tác giả của tác phẩm.

- `product.publication.own_appeals` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)

## `POST /api/v1/works/{work}/revisions/{revision}/appeals`

Tác giả, quyết định bị từ chối còn đủ điều kiện.

- `product.publication.file_appeal` · publication · KEEP · [mã nguồn](../../services/vink-app/src/http/appeals.rs)
- Bộ lọc test: `catalog_matches_api_router`
- Fixture: [error.unauthenticated.json](../../services/vink-app/contracts/http/v1/fixtures/error.unauthenticated.json)
