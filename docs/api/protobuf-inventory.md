# Inventory chuyển đổi Protobuf (Epic #884)

<!-- Sinh bằng cargo xtask api-reference. -->

[Danh mục API](README.md) · [ADR Protobuf](../architecture/protobuf-api-contracts.md)

Mốc khởi điểm đối chiếu từ `4e73bb193cc97848b4359ab6644cadcd26d1ef42` gồm **263 operation** (`baseline_total = 207`).

## Tổng hợp theo bề mặt và lát PR

| Phân nhóm | Số lượng |
| --- | ---: |
| Surface `identity-rpc` | 34 |
| Surface `notifications-rpc` | 13 |
| Surface `product` | 156 |
| Surface `staff` | 60 |
| Nhóm `PR-01` | 2 |
| Nhóm `PR-02` | 46 |
| Nhóm `PR-03` | 56 |
| Nhóm `PR-04` | 51 |
| Nhóm `PR-05` | 48 |
| Nhóm `PR-06` | 60 |
| Trạng thái `compat_alias_pending_retire` | 3 |
| Trạng thái `http_redirect` | 1 |
| Trạng thái `non_business_probe` | 6 |
| Trạng thái `non_business_scratch` | 4 |
| Trạng thái `protobuf_default` | 10 |
| Trạng thái `protobuf_dual` | 239 |

## Ngoại biên ngoài phạm vi API nghiệp vụ

- **HTML SSR:** các trang Leptos SSR (`GET /`, `/@handle`, `/w/:id/:slug`, …) thuộc bề mặt trình duyệt HTML, không nằm trong hợp đồng Protobuf.
- **Tài nguyên tĩnh:** `/pkg/*`, `/assets/*`, font WOFF2, WebP avatar, biểu tượng thương hiệu giữ nguyên HTTP tĩnh bất biến.
- **Giao thức bên ngoài:** TLS/HTTP edge (Cloudflare), PostgreSQL wire protocol, và email outbox giữ nguyên theo chủ sở hữu tương ứng.

## Danh mục chi tiết

| `operation_id` | Surface | Provider | Callers | PR | Trạng thái wire | Schema / Lý do |
| --- | --- | --- | --- | --- | --- | --- |
| `product.follow.public_followers` | `product` | `vink-app` | `vink-web` | `PR-01` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.set_follow` | `product` | `vink-app` | `vink-web` | `PR-01` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `identity-rpc.health.live` | `identity-rpc` | `vink-identity` | `ops-probe` | `PR-02` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::tests::health_live_probe_stays_minimal_json`) |
| `identity-rpc.health.ready` | `identity-rpc` | `vink-identity` | `ops-probe` | `PR-02` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::tests::health_ready_probe_reports_database_and_caller_state`) |
| `identity-rpc.identity.account_deletion_challenges` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.account_deletion_confirm` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.account_deletion_finish` | `identity-rpc` | `vink-identity` | `vink-worker` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.account_deletion_pending` | `identity-rpc` | `vink-identity` | `vink-worker` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.account_deletion_status` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.accounts_created` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.capabilities` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.email_change_challenges` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.email_change_complete` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.email_verified` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.google_cancel` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.google_complete` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.google_link_complete` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.google_start` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_register` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_register_challenges` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_register_revoke` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_register_verify` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_reset_challenges` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_reset_complete` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_reset_status` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.password_sign_in` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.product_session_reference` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_default` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.second_factor` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.sessions_revoke` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.sign_in_challenges` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.sign_in_complete` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.staff_member_by_email` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.staff_member_emails` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.staff_reauthentication` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `identity-rpc.identity.verify_credential` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-02` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `notifications-rpc.health.live` | `notifications-rpc` | `vink-notifications` | `ops-probe` | `PR-02` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::tests::health_live_probe_stays_minimal_json`) |
| `notifications-rpc.health.ready` | `notifications-rpc` | `vink-notifications` | `ops-probe` | `PR-02` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::tests::health_ready_probe_reports_scope_database_and_caller_state`) |
| `notifications-rpc.notifications.count` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_dual` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.groups` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_dual` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.ingest` | `notifications-rpc` | `vink-notifications` | `vink-worker` | `PR-02` | `protobuf_dual` | vink/notifications/ingest/v1/ingest.proto |
| `notifications-rpc.notifications.mark_all_read` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_dual` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.push_config` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_default` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.push_deny_session` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_default` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.push_register` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_default` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.push_revoke` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_default` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.push_update` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_default` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.read` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_dual` | vink/notifications/inbox/v1/inbox.proto |
| `notifications-rpc.notifications.seen` | `notifications-rpc` | `vink-notifications` | `vink-app` | `PR-02` | `protobuf_dual` | vink/notifications/inbox/v1/inbox.proto |
| `product.auth.account` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.complete` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.deletion_challenges` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.deletion_confirm` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.deletion_status` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.email` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.login` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.logout` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.password_login_compat` | `product` | `vink-app` | `compat-web-legacy` | `PR-03` | `compat_alias_pending_retire` | Đường dẫn tương thích cho bundle Web cũ trong cửa sổ rollback (#824); đối soát gỡ bỏ ở PR 03/04 |
| `product.auth.password_register` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.principal` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.register` | `product` | `vink-app` | `compat-web-legacy` | `PR-03` | `compat_alias_pending_retire` | Đường dẫn tương thích cho bundle Web cũ trong cửa sổ rollback (#824); đối soát gỡ bỏ ở PR 03/04 |
| `product.auth.registration_challenge` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.registration_session_revoke` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.registration_verify` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.reset_challenges` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.reset_complete` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.reset_status` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.session` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.start` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.two_factor.cancel` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.cancel_setup` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.complete` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.confirm` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.disable` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.regenerate` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.setup` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.status` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.verification` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-03` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.follow.membership` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.own_followers` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.own_following` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.public_following` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.receipt` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.follow.viewer_relationship` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/follow/v1/follow.proto |
| `product.handle.own` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.handle.receipt` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.handle.write` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.notifications.comment_decision` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.count` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.endorsers` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.list` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.mark_all_read` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.push_config` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_default` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.push_register` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_default` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.push_revoke` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_default` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.push_update` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_default` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.read` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.seen` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.notifications.work_decision` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/notifications/v1/notifications.proto |
| `product.profile.catalogue` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.profile.own` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.profile.receipt` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.profile.resolve` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.profile.save` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `product.profile.write_avatar` | `product` | `vink-app` | `vink-web` | `PR-03` | `protobuf_dual` | vink/product/profile/v1/profile.proto |
| `identity-rpc.identity.factor_recovery` | `identity-rpc` | `vink-identity` | `vink-app` | `PR-04` | `protobuf_dual` | vink/identity/rpc/v1/identity.proto |
| `product.auth.google_callback` | `product` | `vink-app` | `browser-navigation` | `PR-04` | `http_redirect` | OAuth callback trả 303 See Other về /me không có DTO, đặt ngoài wire::negotiate để nhận Accept: text/html |
| `product.auth.google_cancel` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.google_link_complete` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.google_start` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/auth/v1/auth.proto |
| `product.auth.two_factor.recovery.cancel` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-04` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.recovery.challenge` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-04` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.recovery.complete` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-04` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.recovery.request` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-04` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.auth.two_factor.recovery.status` | `product` | `vink-app` | `planned-web-1452, planned-web-1453` | `PR-04` | `protobuf_dual` | vink/product/factor/v1/factor.proto |
| `product.collections.author_list` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.change` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.context` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.create` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.owner_detail` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.owner_list` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.public_detail` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.collections.related` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/collections/v1/collections.proto |
| `product.drafts.create_draft` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.get_draft` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.list_author_works` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.list_drafts` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.read_image` | `product` | `vink-app` | `planned-web-1220` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.receive_image` | `product` | `vink-app` | `planned-web-1218` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.reserve_image` | `product` | `vink-app` | `planned-web-1218` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.drafts.save_draft` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/writing/v1/writing.proto |
| `product.publication.capture` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.delete` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.file_appeal` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.own_appeals` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.public` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.reader` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.reader_image` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.request_public` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.review` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.set_private` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.state` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.submit` | `product` | `vink-app` | `compat-web-legacy` | `PR-04` | `compat_alias_pending_retire` | Giữ JSON cho bundle Web cũ trong cửa sổ rollback (#824); bundle hiện tại dùng /publication/request-public |
| `product.publication.submitted_image` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.publication.submitted_revision` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/publication/v1/publication.proto |
| `product.recent_reads.list` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.recent_reads.record` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.saved_works.list` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.saved_works.set_delete` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.saved_works.set_put` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.saved_works.state` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/saved_works/v1/saved_works.proto |
| `product.tags.get_draft_tags` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/tags/v1/tags.proto |
| `product.tags.list_tags` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/tags/v1/tags.proto |
| `product.tags.resolve_tag` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/tags/v1/tags.proto |
| `product.tags.save_draft_tags` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/tags/v1/tags.proto |
| `product.tags.suggest_tags` | `product` | `vink-app` | `vink-web` | `PR-04` | `protobuf_dual` | vink/product/tags/v1/tags.proto |
| `product.author_discovery.search` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discovery/v1/discovery.proto |
| `product.discovery.list_works` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discovery/v1/discovery.proto |
| `product.discussion.get_discussion` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.get_linked_public_comment` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.get_own_comments` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.get_public_discussion` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.get_public_replies` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.get_replies` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.remove_comment` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.set_settings` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.discussion.submit_comment` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discussion/v1/discussion.proto |
| `product.endorsement.get_endorsement_summaries` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/endorsement/v1/endorsement.proto |
| `product.endorsement.get_own_endorsements` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/endorsement/v1/endorsement.proto |
| `product.endorsement.set_comment_endorsement` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/endorsement/v1/endorsement.proto |
| `product.endorsement.set_work_endorsement` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/endorsement/v1/endorsement.proto |
| `product.feed.following_feed` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discovery/v1/discovery.proto |
| `product.health.live` | `product` | `vink-app` | `ops-probe` | `PR-05` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::catalog_tests::`) |
| `product.health.ready` | `product` | `vink-app` | `ops-probe` | `PR-05` | `non_business_probe` | Probe sức khỏe/sẵn sàng phi nghiệp vụ cho ingress và supervisor; giữ HTTP text/JSON tối giản (kiểm: `http::catalog_tests::`) |
| `product.moderation.add_work_moderation_case_note` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.case_image` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.claim_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.comment_post_review` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.conclude_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.decide_comment` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.escalate_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.get_moderation_queue` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.get_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.hide` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.list_work_moderation_page` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.list_work_moderation_queue` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.open_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.release_work_moderation_case` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.restore` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.unpublish` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.moderation.work_post_review` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `product.reports.detail` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reports/v1/reports.proto |
| `product.reports.queue` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reports/v1/reports.proto |
| `product.reports.resolve` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reports/v1/reports.proto |
| `product.reports.submit` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reports/v1/reports.proto |
| `product.reputation.board_page` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reputation/v1/reputation.proto |
| `product.reputation.score` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/reputation/v1/reputation.proto |
| `product.sketches.detail` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/sketches/v1/sketches.proto |
| `product.sketches.list` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/sketches/v1/sketches.proto |
| `product.taxonomy_playground.change` | `product` | `vink-app` | `dev-scratch` | `PR-05` | `non_business_scratch` | Route thử nghiệm taxonomy chỉ mount ở cấu hình scratch (taxonomy_playground); không phát hành production |
| `product.taxonomy_playground.fixtures` | `product` | `vink-app` | `dev-scratch` | `PR-05` | `non_business_scratch` | Route thử nghiệm taxonomy chỉ mount ở cấu hình scratch (taxonomy_playground); không phát hành production |
| `product.taxonomy_playground.run` | `product` | `vink-app` | `dev-scratch` | `PR-05` | `non_business_scratch` | Route thử nghiệm taxonomy chỉ mount ở cấu hình scratch (taxonomy_playground); không phát hành production |
| `product.taxonomy_playground.snapshot` | `product` | `vink-app` | `dev-scratch` | `PR-05` | `non_business_scratch` | Route thử nghiệm taxonomy chỉ mount ở cấu hình scratch (taxonomy_playground); không phát hành production |
| `product.work_views.record_work_view` | `product` | `vink-app` | `vink-web` | `PR-05` | `protobuf_dual` | vink/product/discovery/v1/discovery.proto |
| `staff.analytics.overview` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/analytics/v1/analytics.proto |
| `staff.auth.complete` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/auth/v1/auth.proto |
| `staff.auth.login` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/auth/v1/auth.proto |
| `staff.auth.logout` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/common/v1/common.proto |
| `staff.auth.reauthentication` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/auth/v1/auth.proto |
| `staff.auth.session` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/auth/v1/auth.proto |
| `staff.moderation.add_member` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.appeal` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.appeal_image` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.appeal_page` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.appeals` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.appoint` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.automation` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.automation_mode` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.case_image` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.claim_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.comment` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.comment_decision` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.comment_history` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.comment_post_review` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.comments` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.conclude_appeal` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.conclude_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.correct_work` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.create_grant` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.create_group` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.escalate_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.grants` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.group` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.groups` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.hide` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.member` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.members` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.note_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.open_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.release_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.remove_member` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.renew` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.restore` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.revoke_appointment` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.revoke_grant` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/common/v1/common.proto |
| `staff.moderation.seat_add` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.seat_reauth` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/auth/v1/auth.proto |
| `staff.moderation.seat_remove` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.seats` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.system_audit` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.system_status` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.takeover_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.unpublish` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.work_case` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.work_history` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/moderation/v1/moderation.proto |
| `staff.moderation.work_page` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.work_post_review` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.moderation.work_queue` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/product/moderation/v1/moderation.proto |
| `staff.reports.detail` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
| `staff.reports.feedback.detail` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
| `staff.reports.feedback.queue` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
| `staff.reports.feedback.resolve` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
| `staff.reports.queue` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
| `staff.reports.resolve` | `staff` | `vink-app` | `vink-admin-web` | `PR-06` | `protobuf_dual` | vink/staff/reports/v1/reports.proto |
