# Private RPC

<!-- Sinh bằng cargo xtask api-reference. -->

[Danh mục API](README.md)

## Identity · `GET /health/live`

Tiến trình có thể kết nối Unix socket.

- `identity-rpc.health.live` · health · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::health_live_probe_stays_minimal_json`

## Identity · `GET /health/ready`

Tiến trình có thể kết nối Unix socket.

- `identity-rpc.health.ready` · health · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::health_ready_probe_reports_database_and_caller_state`

## Identity · `POST /identity/v1/account-deletion/challenges`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.account_deletion_challenges` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/account-deletion/confirm`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.account_deletion_confirm` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/account-deletion/finish`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.account_deletion_finish` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `GET /identity/v1/account-deletion/pending`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.account_deletion_pending` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/account-deletion/status`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.account_deletion_status` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `GET /identity/v1/capabilities`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.capabilities` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_handles_accept_content_type_and_malformed_pb`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [capabilities.email_code.json](../../services/vink-identity/contracts/rpc/v1/fixtures/capabilities.email_code.json), [capabilities.native.json](../../services/vink-identity/contracts/rpc/v1/fixtures/capabilities.native.json), [capabilities.not_configured.json](../../services/vink-identity/contracts/rpc/v1/fixtures/capabilities.not_configured.json), [capabilities.password.json](../../services/vink-identity/contracts/rpc/v1/fixtures/capabilities.password.json)

## Identity · `POST /identity/v1/email-change/challenges`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.email_change_challenges` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [challenge.issued.json](../../services/vink-identity/contracts/rpc/v1/fixtures/challenge.issued.json), [email_change.challenge.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/email_change.challenge.request.json)

## Identity · `POST /identity/v1/email-change/complete`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.email_change_complete` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [email_change.changed.json](../../services/vink-identity/contracts/rpc/v1/fixtures/email_change.changed.json), [email_change.complete.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/email_change.complete.request.json), [email_change.rejected.json](../../services/vink-identity/contracts/rpc/v1/fixtures/email_change.rejected.json)

## Identity · `POST /identity/v1/email/verified`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.email_verified` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/google/cancel`

Unix socket; UID caller được cấu hình; mở ngay cả khi tắt cờ Google; no-store.

- `identity-rpc.identity.google_cancel` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/google.rs)
- Bộ lọc test: `http::tests::google_routes_stay_closed_when_disabled_and_keep_cancel_available`
- Fixture: [google.cancel.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.cancel.request.json), [google.cancel.response.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.cancel.response.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/google/complete`

Unix socket; UID caller được cấu hình; yêu cầu native + VINK_IDENTITY_GOOGLE_*; T1 trước I/O Google; no-store.

- `identity-rpc.identity.google_complete` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/google.rs)
- Bộ lọc test: `http::tests::google_routes_stay_closed_when_disabled_and_keep_cancel_available`
- Fixture: [google.complete.request.code.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.request.code.json), [google.complete.request.error.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.request.error.json), [google.complete.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.authenticated.json), [google.complete.confirm_required.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.confirm_required.json), [google.complete.rejected.closed.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.rejected.closed.json), [google.complete.rejected.cancelled.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.rejected.cancelled.json), [google.complete.rejected.email_unverified.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.rejected.email_unverified.json), [google.complete.rejected.account_disabled.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.rejected.account_disabled.json), [google.complete.rejected.provider_unavailable.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.complete.rejected.provider_unavailable.json), [error.rate_limited.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.rate_limited.json), [error.authority_not_configured.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.authority_not_configured.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/google/link/complete`

Unix socket; UID caller được cấu hình; yêu cầu native + VINK_IDENTITY_GOOGLE_*; no-store.

- `identity-rpc.identity.google_link_complete` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/google.rs)
- Bộ lọc test: `http::tests::google_routes_stay_closed_when_disabled_and_keep_cancel_available`
- Fixture: [google.link.complete.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.request.json), [google.link.complete.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.authenticated.json), [google.link.complete.rejected.invalid_code.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.rejected.invalid_code.json), [google.link.complete.rejected.challenge_closed.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.rejected.challenge_closed.json), [google.link.complete.rejected.already_linked.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.rejected.already_linked.json), [google.link.complete.rejected.account_disabled.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.link.complete.rejected.account_disabled.json), [error.authority_not_configured.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.authority_not_configured.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/google/start`

Unix socket; UID caller được cấu hình; yêu cầu native + VINK_IDENTITY_GOOGLE_*; no-store.

- `identity-rpc.identity.google_start` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/google.rs)
- Bộ lọc test: `http::tests::google_routes_stay_closed_when_disabled_and_keep_cancel_available`
- Fixture: [google.start.response.json](../../services/vink-identity/contracts/rpc/v1/fixtures/google.start.response.json), [error.authority_not_configured.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.authority_not_configured.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/register`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_register` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [password.register.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.register.authenticated.json), [password.register.rejected.username_taken.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.register.rejected.username_taken.json), [password.register.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.register.request.json), [password.register.request.password_only.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.register.request.password_only.json)

## Identity · `POST /identity/v1/password/register/challenges`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_register_challenges` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [challenge.issued.json](../../services/vink-identity/contracts/rpc/v1/fixtures/challenge.issued.json), [sign_in.challenge.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.challenge.request.json)

## Identity · `POST /identity/v1/password/register/revoke`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_register_revoke` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/register/verify`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_register_verify` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/reset/challenges`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_reset_challenges` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/reset/complete`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_reset_complete` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/reset/status`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_reset_status` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/password/sign-in`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.password_sign_in` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.invalid_identifier.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.invalid_identifier.json), [password.sign_in.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.authenticated.json), [password.sign_in.rejected.invalid_credentials.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.rejected.invalid_credentials.json), [password.sign_in.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.request.json), [password.sign_in.request.email.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.request.email.json), [password.sign_in.request.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.request.staff.json), [password.sign_in.second_factor.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.second_factor.staff.json)

## Identity · `POST /identity/v1/password/staff-reauthentication`

Unix socket, UID App, phiên Staff còn hiệu lực và mật khẩu, no-store.

- `identity-rpc.identity.staff_reauthentication` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [password.staff_reauthentication.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.staff_reauthentication.json), [password.sign_in.second_factor.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.second_factor.staff.json), [password.sign_in.rejected.invalid_credentials.json](../../services/vink-identity/contracts/rpc/v1/fixtures/password.sign_in.rejected.invalid_credentials.json), [error.credential_rejected.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.credential_rejected.json)

## Identity · `POST /identity/v1/second-factor`

Unix socket; UID caller được cấu hình; xác minh phiên hoặc lượt chờ; no-store.

- `identity-rpc.identity.second_factor` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/factors.rs)
- Bộ lọc test: `http::factors::tests::golden_factor_contract`
- Fixture: [factor.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.request.json), [factor.response.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.response.json), [factor.required.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.required.json), [factor.setup.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.setup.json), [factor.codes.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.codes.json), [factor.status.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.status.json), [factor.challenge.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.challenge.json), [factor.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.authenticated.json), [factor.used.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.used.json), [factor.verify.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.verify.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/second-factor/recovery`

Unix socket; UID caller được cấu hình; xác minh phiên hoặc lượt chờ; no-store.

- `identity-rpc.identity.factor_recovery` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http/factor_recovery.rs)
- Bộ lọc test: `http::factor_recovery::tests::recovery_contract`
- Fixture: [factor.recovery.inspect.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.inspect.json), [factor.recovery.subject.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.subject.json), [factor.recovery.challenge.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.challenge.json), [factor.recovery.issued.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.issued.json), [factor.recovery.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.request.json), [factor.recovery.active.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.active.json), [factor.recovery.status.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.status.json), [factor.recovery.absent.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.absent.json), [factor.recovery.complete.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.complete.json), [factor.recovery.completed.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.completed.json), [factor.recovery.cancel.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.cancel.json), [factor.recovery.cancelled.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.cancelled.json), [factor.recovery.invalidate.json](../../services/vink-identity/contracts/rpc/v1/fixtures/factor.recovery.invalidate.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/sessions/product-reference`

Chỉ peer App đã xác thực qua Unix socket; tham chiếu không đăng nhập; no-store.

- `identity-rpc.identity.product_session_reference` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json)

## Identity · `POST /identity/v1/sessions/revoke`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.sessions_revoke` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [session.revoke.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/session.revoke.request.json), [session.revoke.request.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/session.revoke.request.staff.json), [session.revoked.json](../../services/vink-identity/contracts/rpc/v1/fixtures/session.revoked.json)

## Identity · `POST /identity/v1/sign-in/challenges`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.sign_in_challenges` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [challenge.issued.json](../../services/vink-identity/contracts/rpc/v1/fixtures/challenge.issued.json), [sign_in.challenge.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.challenge.request.json)

## Identity · `POST /identity/v1/sign-in/complete`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.sign_in_complete` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [sign_in.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.authenticated.json), [sign_in.authenticated.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.authenticated.staff.json), [sign_in.complete.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.complete.request.json), [sign_in.complete.request.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.complete.request.staff.json), [sign_in.rejected.json](../../services/vink-identity/contracts/rpc/v1/fixtures/sign_in.rejected.json)

## Identity · `POST /identity/v1/staff/members/by-email`

Unix peer UID của App và credential Staff hiện hành. Tra đúng email đã xác minh, trả subject hoặc null.

- `identity-rpc.identity.staff_member_by_email` · identity · NEW · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [staff.member.subject.json](../../services/vink-identity/contracts/rpc/v1/fixtures/staff.member.subject.json)

## Identity · `POST /identity/v1/staff/members/emails`

Unix peer UID của App và credential Staff hiện hành. Tra theo lô email đã xác minh (tối đa 100 subject), phân biệt verified/absent/deleted.

- `identity-rpc.identity.staff_member_emails` · identity · NEW · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::all_protobuf_business_routes_decode_and_reach_authority_boundary`
- Fixture: [staff.members.emails.response.json](../../services/vink-identity/contracts/rpc/v1/fixtures/staff.members.emails.response.json)

## Identity · `GET /identity/v1/statistics/accounts-created`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.accounts_created` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `accounts_created_by_vietnam_day`
- Fixture: [accounts_created.json](../../services/vink-identity/contracts/rpc/v1/fixtures/accounts_created.json), [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json)

## Identity · `POST /identity/v1/verify-credential`

Unix socket; UID caller được cấu hình; no-store.

- `identity-rpc.identity.verify_credential` · identity · DOCUMENT · [mã nguồn](../../services/vink-identity/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_handles_accept_content_type_and_malformed_pb`
- Fixture: [error.caller_unauthenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.deadline_exceeded.json](../../services/vink-identity/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [verify.authenticated.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.authenticated.json), [verify.authenticated.automation.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.authenticated.automation.json), [verify.authenticated.session.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.authenticated.session.json), [verify.authenticated.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.authenticated.staff.json), [verify.rejected.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.rejected.json), [verify.rejected.revoked.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.rejected.revoked.json), [verify.rejected.wrong_purpose.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.rejected.wrong_purpose.json), [verify.request.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.request.json), [verify.request.automation.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.request.automation.json), [verify.request.staff.json](../../services/vink-identity/contracts/rpc/v1/fixtures/verify.request.staff.json)

## Notifications · `GET /health/live`

Tiến trình có thể kết nối Unix socket.

- `notifications-rpc.health.live` · health · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::health_live_probe_stays_minimal_json`

## Notifications · `GET /health/ready`

Tiến trình có thể kết nối Unix socket.

- `notifications-rpc.health.ready` · health · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::health_ready_probe_reports_scope_database_and_caller_state`

## Notifications · `GET /v1/inboxes/{recipient}/count`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.count` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `inbox_socket`
- Fixture: [count.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/count.response.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.recovering.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.recovering.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json)

## Notifications · `GET /v1/inboxes/{recipient}/groups`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.groups` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `inbox_socket`
- Fixture: [groups.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/groups.response.json), [groups.populated.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/groups.populated.response.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.recovering.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.recovering.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json), [error.invalid_cursor.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_cursor.json)

## Notifications · `POST /v1/inboxes/{recipient}/mark-all-read`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.mark_all_read` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `inbox_socket`
- Fixture: [mark_all_read.request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/mark_all_read.request.json), [mark_all_read.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/mark_all_read.response.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.recovering.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.recovering.json), [error.invalid_snapshot.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_snapshot.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json), [error.idempotency_key_reused.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.idempotency_key_reused.json)

## Notifications · `POST /v1/inboxes/{recipient}/push/config`

Runtime fixture #938, chỉ Gateway trên inbox socket; authority từ Product; no-store.

- `notifications-rpc.notifications.push_config` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http/web_push.rs)
- Bộ lọc test: `http::tests::web_push_contract::`
- Điều kiện mount: `inbox_socket`
- Fixture: [web-push.contract.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.contract.json), [web-push.key-lifecycle.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.key-lifecycle.json)

## Notifications · `POST /v1/inboxes/{recipient}/push/register`

Runtime fixture #938, chỉ Gateway trên inbox socket; authority từ Product; no-store.

- `notifications-rpc.notifications.push_register` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http/web_push.rs)
- Bộ lọc test: `http::tests::web_push_contract::`
- Điều kiện mount: `inbox_socket`
- Fixture: [web-push.contract.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.contract.json)

## Notifications · `POST /v1/inboxes/{recipient}/push/revoke`

Runtime fixture #938, chỉ Gateway trên inbox socket; authority từ Product; no-store.

- `notifications-rpc.notifications.push_revoke` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http/web_push.rs)
- Bộ lọc test: `http::tests::web_push_contract::`
- Điều kiện mount: `inbox_socket`
- Fixture: [web-push.contract.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.contract.json)

## Notifications · `PUT /v1/inboxes/{recipient}/push/update`

Runtime fixture #938, chỉ Gateway trên inbox socket; authority từ Product; no-store.

- `notifications-rpc.notifications.push_update` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http/web_push.rs)
- Bộ lọc test: `http::tests::web_push_contract::`
- Điều kiện mount: `inbox_socket`
- Fixture: [web-push.contract.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.contract.json)

## Notifications · `POST /v1/inboxes/{recipient}/read`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.read` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `inbox_socket`
- Fixture: [read.request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/read.request.json), [read.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/read.response.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.recovering.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.recovering.json), [error.not_found.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.not_found.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json), [error.invalid_group_version.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_group_version.json), [error.idempotency_key_reused.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.idempotency_key_reused.json)

## Notifications · `POST /v1/inboxes/{recipient}/seen`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.seen` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `inbox_socket`
- Fixture: [seen.request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/seen.request.json), [seen.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/seen.response.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.recovering.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.recovering.json), [error.invalid_snapshot.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_snapshot.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json), [error.idempotency_key_reused.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.idempotency_key_reused.json)

## Notifications · `POST /v1/ingest`

Unix socket; UID caller được cấu hình; no-store.

- `notifications-rpc.notifications.ingest` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http.rs)
- Bộ lọc test: `http::tests::protobuf_dual_negotiation_and_routes_fail_closed`
- Điều kiện mount: `ingest_socket`
- Fixture: [ingest.request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/ingest.request.json), [ingest.response.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/ingest.response.json), [web-push.decision-intents.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.decision-intents.json), [error.caller_unauthenticated.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.caller_unauthenticated.json), [error.invalid_request.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.invalid_request.json), [error.deadline_exceeded.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.deadline_exceeded.json), [error.unknown_route.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.unknown_route.json), [error.dependency_unavailable.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.dependency_unavailable.json), [error.batch_too_large.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/error.batch_too_large.json)

## Notifications · `POST /v1/push/deny-session`

Peer App xác thực trên inbox socket; chỉ tham chiếu phiên Product; no-store.

- `notifications-rpc.notifications.push_deny_session` · notifications · DOCUMENT · [mã nguồn](../../services/vink-notifications/src/http/web_push.rs)
- Bộ lọc test: `http::tests::catalog_matches_router`
- Điều kiện mount: `inbox_socket`
- Fixture: [web-push.contract.json](../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.contract.json)

[Hợp đồng Identity](../../services/vink-identity/contracts/rpc/v1/README.md) · [Hợp đồng Notifications](../../services/vink-notifications/contracts/rpc/v1/README.md)
