# Ranh giới PostgreSQL và Identity

## Trạng thái hiện hành (4 chiều)

| Chiều | Trạng thái | Nguồn |
| --- | --- | --- |
| **Product decision** | Phân tách dữ liệu tác phẩm / tài khoản / thông báo theo owner độc lập (`ACC-01`, `ACC-02`, `INV-05`, `NOTIF-*`) | [PRD](../product/requirements.md) |
| **Architecture decision** | `PROVISIONAL` cho ranh giới sở hữu và xác thực peer UID (`D-05@r1 PROVISIONAL`, chưa `Accepted`; DiscourseConnect bị loại 03/11/2026) | [ADR D-05](../domains/accounts/authentication-authority.md), [decision log](decision-log.md) |
| **Implementation level** | Ba owner PostgreSQL (`vink`, `vink_identity`, `vink_notifications`) trên cùng instance local/dev; `vink-store-postgres`; `vink-identity` và `vink-notifications` qua Unix socket | [services/postgres](../../services/postgres/README.md), [vink-identity](../../services/vink-identity/README.md), [vink-notifications](../../services/vink-notifications/README.md) |
| **Verification evidence** | Kiểm chứng tại SHA chạy cụ thể qua `cargo xtask verify postgres` và `verify quick`; không suy ra từ bản thiết kế này | [Engineering](../engineering/README.md), [bảng tính năng](../engineering/feature-map.md) |

## Ranh giới sở hữu hiện hành

1. **Một instance, ba database theo owner:** khớp [provision.sh](../../services/postgres/provision.sh) và [provision.env.example](../../services/postgres/provision.env.example):
   - `vink` — database nghiệp vụ của `vink-app` (tác phẩm, bản thảo, kiểm duyệt, thảo luận, bộ sưu tập, `principal_bindings`, khám phá).
   - `vink_identity` — database của `vink-identity` (tài khoản, email xác minh, mật khẩu, challenge, phiên, mail outbox).
   - `vink_notifications` — database của `vink-notifications` (receipt, nhóm inbox, dấu Thấm/Ưng, Web Push intents/subscriptions).
   Không cấp quyền chéo, không foreign key xuyên database, không `dblink`/`postgres_fdw`, không dùng chung database, cookie hay session với Cantos/VOT.
2. **Ba loại credential (7 role/tài khoản cho 3 owner):**
   - **Bootstrap/operator (`vink`, superuser):** chỉ dùng cho provisioning, backup/restore và test harness local (`VINK_TEST_DATABASE_URL`); không cấp cho bất kỳ binary ứng dụng nào.
   - **Migrator mỗi owner (`vink_app_migrator`, `vink_identity_migrator`, `vink_notifications_migrator`):** `CONNECT` DB của mình, `CREATE` trong schema `public`, sở hữu object; không `SUPERUSER`/`CREATEDB`/`CREATEROLE`. Đọc qua `VINK_MIGRATE_DATABASE_URL`, `VINK_IDENTITY_MIGRATE_DATABASE_URL`, `VINK_NOTIFICATIONS_MIGRATE_DATABASE_URL` (không fallback sang runtime URL).
   - **Runtime mỗi owner (`vink_app_runtime`, `vink_identity_runtime`, `vink_notifications_runtime`):** `CONNECT` DB của mình, DML trên bảng, chỉ `SELECT` trên `_sqlx_migrations`; không DDL, không `TEMP`, không truy cập DB khác.
   `PUBLIC` bị thu `CONNECT`/`TEMPORARY` trên cả ba database owner; không role nào là thành viên role khác (kể cả `pg_read_all_data`). Chi tiết lệnh, migrate và backup/restore xem [runbook PostgreSQL](../../services/postgres/README.md).
3. **Hạ tầng dùng chung:** [packages/store-postgres](../../packages/store-postgres/README.md) (`vink-store-postgres`) giữ pool, vòng đời migration, kiểm tra trạng thái schema và phân loại lỗi kết nối; từng service tự giữ SQL, row mapping và `migrations/` riêng.
4. **Giao tiếp liên tiến trình:**
   - [vink-identity](../../services/vink-identity/README.md) nghe HTTP/1.1 trên một Unix socket (`VINK_IDENTITY_SOCKET`) và xác thực caller theo OS user (`SO_PEERCRED` / `VINK_IDENTITY_CALLER_UID`); App kiểm ngược server UID.
   - [vink-notifications](../../services/vink-notifications/README.md) tách hai Unix socket riêng theo vai trò (`ingest` cho `vink-worker` và `inbox` cho `vink-app`), mỗi socket chỉ nhận đúng UID caller được phép.
   - Không mở cổng TCP cho hai service nội bộ này.
5. **Ngữ nghĩa xác thực & `principal_bindings`:** Xem owner tại [ADR D-05](../domains/accounts/authentication-authority.md) và [runbook Auth](../domains/accounts/authentication-operations.md) (tránh nhân bản quy tắc phiên/credential tại đây).

## Điểm còn mở (`OPEN` / `PROVISIONAL`)

- Phê duyệt kiến trúc auth authority (`D-05`, hiện `PROVISIONAL`, chưa `Accepted`).
- Có tách instance PostgreSQL riêng cho Identity / Notifications ở môi trường production hay không (tài liệu này **không** chốt topology production).
- Quy trình tương đương trên PostgreSQL managed không có quyền superuser.
- Giao thức mạng nội bộ (ví dụ mTLS) khi triển khai các service trên các host tách biệt.

## Giới hạn đã biết

- `postgres` và `template1` vẫn mở `CONNECT` cho `PUBLIC` theo mặc định PostgreSQL; chúng không chứa dữ liệu Vink. Provisioning chỉ báo, không đổi database ngoài ba owner.
- Object ngoài schema `public` (ví dụ `_sqlx_test` do harness cũ tạo) không được nhận quyền sở hữu hay cấp quyền; runtime không có `USAGE` trên chúng.
- `CREATE ROLE ... PASSWORD` gửi chuỗi tới server; production nên truyền SCRAM verifier tạo sẵn và không bật `log_statement` cho DDL khi provisioning.
- Healthcheck container chỉ chứng minh server nhận kết nối, không chứng minh schema hay quyền; dùng `provision.sh --check` và `/health/ready` của từng service.

## Lịch sử thiết kế bootstrap (02/11/2026)

Thiết kế ban đầu ngày 02/11/2026 (base `develop@5afb00b29c85965dc115718e6ada5a4dcd95399b`, tiền lệ tham khảo Cantos `7649017c` và vot-workspace `f3fea641`) khởi tạo mô hình 2 database (`vink`, `vink_identity`) với 5 credential, kế hoạch 3 commit trên `codex/identity-postgres-boundaries` và giải pháp mapping `principal_bindings`. Khi Notifications v1 được tách thành service riêng (`#347`), owner thứ ba `vink_notifications` được bổ sung vào cùng cơ chế provisioning. Bản đầy đủ bảng `HOW — trước thay đổi`, 3 lát commit và bảng trạng thái thời điểm 02/11/2026 giữ nguyên tại [snapshot lịch sử trước đối soát](https://github.com/loveoverflowcom/vink/blob/f03e7916759eae53b48c949ad5916e3586a64f15/docs/architecture/identity-database-boundaries.md).
