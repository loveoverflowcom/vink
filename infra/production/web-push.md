# Phát hành và khôi phục Web Push V1

[Issue #941](https://github.com/loveoverflowcom/vink/issues/941) · [Epic #936](https://github.com/loveoverflowcom/vink/issues/936) · [Hợp đồng Web Push](../../docs/domains/notifications/web-push.md)

## Trạng thái và điều kiện canary

Gói release có thể phục vụ Service Worker khi Web Push vẫn tắt. Cấu hình mặc định giữ Notifications
trên mạng DB nội bộ và không cấp quyền đăng ký. `VERIFIED_ROUTES` trong [transport](../../services/vink-notifications/src/web_push/transport.rs)
đang rỗng. Bản này chưa đủ điều kiện gửi qua provider thật. Trạng thái rollout của #941 là `NOT_RUN`.

- Owner Web/edge lưu hai gói standalone đã kiểm theo SHA, script digest và chứng cứ boot.
- Owner Notifications giữ khóa và epoch của môi trường. Owner App giữ danh sách principal canary.
- Owner môi trường duyệt egress, phạm vi browser/provider, cửa sổ phát hành và quyền rollback.
  Dùng môi trường qualification riêng và account thử. Trước khi đưa tuyến vào registry, xác minh
  đúng VAPID key được nhận và key khác bị từ chối theo RFC 8292 r3 trên từng tuyến. Dùng cùng giới
  hạn DNS/TLS và phiên bản provider/browser sẽ bật. Chỉ Notifications cần đường ra DNS đã duyệt
  và TLS `443` tới provider đã qualification. Giữ RPC Unix socket, mạng DB và inbound như cũ.
- Xác minh provider nhận, thiết bị hiển thị, click theo phiên hiện tại và chế độ thu hồi. Tách kết
  quả này khỏi `PASS` local. Chỉ lập canary cho các tuyến đủ bằng chứng.

## Chuẩn bị artifact và runtime

1. Dựng và giữ `target/spa/index.html`, `target/spa/_v/<sha>/pkg` và `target/spa/vink-service-worker.js`
   cùng SHA. Stage A → B và B → A bằng [quy trình standalone](../../docs/engineering/edge-frontend-implementation.md#đóng-gói-phát-hành-và-rollback-fe).
   Với path `/vink-service-worker.js`, so byte decoded và ETag với SHA-256 source, GET/HEAD/304,
   MIME `text/javascript`, `Service-Worker-Allowed: /`, CSP và `Cache-Control: no-cache, no-transform`.
   Edge phải bypass cache của URL này. Kiểm Cache Rules và `CF-Cache-Status` trên canonical origin
   sau khi được quyền deploy. Staff, Preview và alias Pages phải từ chối URL đăng ký.
2. Với VPS hiện có, chuẩn bị `/run/vink-prod-push-authority` và `/etc/vink-prod/runtime/notifications-push`
   mode `0700` cho UID/GID runtime. Đồng bộ `RuntimeDirectory` và lệnh `chown` trong unit hoặc drop-in
   đang hiệu lực trước lần boot lại. App sở hữu socket và Notifications chỉ đọc mount này để kết nối.
   Mount secret của Notifications là read-only trong container. Kiểm App và hai socket inbox/ingest
   vẫn ready với hai cờ Web Push vắng mặt.
3. Khi có quyền canary và tuyến đã đạt, cấp một `custody_key` cùng cặp VAPID riêng, ổn định theo
   môi trường. Giữ file JSON mode `0400` cho UID runtime trong secret store ngoài backup DB.
   Theo [schema runtime](../../services/vink-notifications/src/web_push/runtime.rs), dùng
   `environment: "production"`, UUID `epoch` và `activated_at` RFC 3339, `current` và `retiring`
   với `id`, P-256 public bytes, private PKCS#8 DER bytes, `opens` và `closes` RFC 3339.
   `retiring` có thể `null`. Dùng contact đã duyệt, `authority_socket` trỏ tới
   `/run/vink-push-authority/authority.sock`, `authority_uid` là UID App và `kill_file` là
   `/run/vink-push-config/paused`. Đặt `paused` trên host trước khi cấp `VINK_WEB_PUSH_CONFIG`
   trỏ tới tệp đã mount. Runtime từ chối file có group/world permissions hoặc environment
   ngoài registry. Không đưa key, endpoint, session, raw subscription hoặc danh sách principal vào log/PR.
4. Ghi `VINK_WEB_PUSH_CANARY` trong `app-runtime.env` với danh sách principal UUID thử, phân cách
   bằng dấu phẩy. App giới hạn config, đăng ký, thay subscription và quyền gửi theo nhóm này.
   Revoke và thu hồi theo phiên vẫn đi qua authority hiện tại. Với config bị từ chối, App giữ
   đường đọc inbox. Nếu socket cũ còn lại sau crash, chỉ dọn inode sau khi đã xác minh App cũ
   dừng và không còn listener, rồi khởi động lại App với socket riêng.
5. Dùng credential runtime thực thi `vink-notifications maintenance activate-push` khi
   recovery gate mở và epoch đủ điều kiện. Kiểm canary và non-canary khi file `paused` còn đó.
   Chỉ gỡ `paused` sau khi owner môi trường duyệt. Ghi SHA Web/Worker/App/Notifications,
   environment, epoch đã phê duyệt, phạm vi canary, người trực và mốc bắt đầu.

## Theo dõi và dừng

`Web Push queue` ghi `pending`, `retrying`, `expired` và `queue_age_seconds` mỗi 30 giây khi worker
chạy. `accepted_by_provider` biểu thị HTTP 2xx của provider. Theo dõi lỗi ký, key/refusal và retry
riêng với kết quả hiển thị do người kiểm xác nhận. Với quyền đọc DB, lấy số lượng theo `state` và
`terminal_outcome` cho epoch đang theo dõi. Chỉ lấy số đếm và so delta trong cửa sổ ổn định, vì
retention xóa intent/job. `discarded` có thể do thu hồi hoặc tín hiệu bị thay thế. Tín hiệu provider
chưa xác minh, lỗi khóa, mất authority hoặc inbox lệch là điều kiện dừng ngay.

- Ngân sách đóng gói đang thực thi là lõi/startup/tổng WASM `1.180.000 / 1.240.000 / 2.200.000 B`
  Brotli q11. Kiểm thêm số đo [đối chứng trước/sau](../../docs/engineering/web-performance-baseline.md).
  So cold/warm p50 với `baseline × 1,10 + 100 ms`, p95 lab với `baseline × 1,15 + 100 ms` trong cùng
  điều kiện. Dừng promote nếu vượt, hoặc có request SW/API push trước opt-in.
- Owner Notifications ghi ngưỡng ingest và queue-age theo tải mục tiêu trước khi gỡ `paused`.
  Phải giữ ngân sách [Notifications PostgreSQL](../../docs/domains/notifications/implementation.md#77-ngân-sách-và-số-đo)
  và có khoảng để retry trong TTL 300 giây. Dừng canary nếu oldest pending trên 60 giây ở hai lần
  quan sát liên tiếp, không còn acceptance khi có backlog đủ điều kiện hoặc inbox/readiness lỗi.
- Khi dừng, tạo `paused` ở thư mục secret mount. Kiểm worker ngừng claim và gửi mới, kể cả sau
  restart. Lượt đã bàn giao có thể đến muộn. Giữ App, Identity, Notifications và inbox hoạt động.
  Với outage ngắn và backlog còn hợp lệ, chỉ gỡ `paused` sau khi đối chiếu authority/provider.
  Để hủy backlog của lần chạy, giữ pause, bỏ `VINK_WEB_PUSH_CONFIG` để dừng cả ghi intent mới,
  recreate Notifications và smoke inbox. Chạy `maintenance purge` sau TTL để dọn theo retention.
  Dùng epoch mới khi bật lại sau sự cố mất niềm tin vào quyền hoặc muốn loại hẳn backlog cũ.

## Rollback, xoay khóa và restore

1. Pause trước khi đổi edge, key hoặc runtime. Stage lại gói A đã giữ bằng packager mới với B trong
   `--retain`. URL stable lấy worker từ gói đang active. Nếu A có trước #940, URL trả 404 và browser
   có thể còn worker B. Worker B chỉ xử lý push/click trung tính và không có fetch/cache handler.
   Giữ pause, kiểm inbox của tab cũ và tab mới. Ưu tiên rollback về bản đã rehearsal có script cùng scope.
2. Khóa sai hoặc provider từ chối thì giữ pause, khôi phục đúng cặp khóa đã cấp và kiểm lại tuyến.
   Với rotation hợp lệ, đăng ký dùng slot `current`; giữ khóa `retiring` cho binding đã pin key đó.
   Cửa sổ nhận đăng ký của hai version không chồng nhau. Kiểm phiên bản cấu hình hiện hành và buộc
   opt-in lại khi binding cũ mất hiệu lực. Không thay key bytes dưới cùng `id`.
3. Với DB restore, dừng gửi trước khi restore. Đưa bản phục hồi qua `maintenance recovery begin`
   trước khi cho phục vụ, đối soát/replay inbox theo [runbook owner](../../docs/domains/notifications/implementation.md#73-retention-sự-kiện-muộn-và-phục-hồi),
   rồi `maintenance recovery end`. Cấp epoch khác và `activated_at` mới từ ngoài snapshot, chạy
   `activate-push`. Kiểm binding/job cũ bị chặn và phiên thử cần opt-in mới. Sau từng bước smoke
   `/health/ready`, inbox count/page, logout, đổi phiên và không có acceptance của epoch cũ.

## Kết quả rehearsal local

Source `56faf793`, PostgreSQL scratch 17.11, hai chế độ trên cùng binary. Một burst 100 nhận xét,
8 writer, một binding cho mỗi recipient khi bật, drain sau burst qua transport tổng hợp.

| Chỉ số | Push tắt | Push bật |
| --- | ---: | ---: |
| Ingest | 2.921 sự kiện/s | 2.546 sự kiện/s |
| Ingest p50 / p95 / p99 | 1,9 / 9,7 / 10,7 ms | 2,2 / 11,2 / 13,5 ms |
| WAL mỗi sự kiện | 2.286 B | 3.173 B |
| Queue age p50 / max | Không sinh job | 107 / 150 ms, 100 lượt fake accept |

Lệnh đo `cargo test --locked -p vink-notifications --test postgres web_push_ingest_and_queue_budget -- --ignored --nocapture --test-threads=1`
dùng `DATABASE_URL` trỏ cluster scratch. `cargo xtask verify api live --scenario notifications-web-push`
đã qua với App, Identity, Notifications thật và provider tổng hợp. Bao gồm kill switch, outage,
inbox/readiness khi push gián đoạn, logout và đổi epoch sau restore. Dùng các test PostgreSQL
`rotation_pauses_admission_until_a_retiring_slot_can_be_released` và
`unapplied_key_material_cannot_claim_a_pinned_job` để kiểm cửa sổ rotation và key sai.

Chrome Headless qua workerd local đã đổi A → B → A với cùng registration và URL, dùng hai script
fixture có marker xác nhận bản active. Cả hai ETag trả 304 khi khớp bản đang phục vụ. Phép đo
[startup Web](../../docs/engineering/web-performance-baseline.md#chi-phí-khởi-động-của-web-push-940-941)
dùng gói release thật. TLS, egress, provider thật và hiển thị OS chờ qualification.

## Ma trận thiết bị thật

Ghi OS/browser/version, SHA, môi trường, provider và kết quả từng bước. Trong ô lifecycle ghi riêng
bản tin ở foreground, background và sau đóng tab. Ở ô click và revoke, kiểm phiên A, logout và
đổi sang B. Kết quả dưới đây chưa có máy/account và tuyến đủ điều kiện cho lần chạy #941.

| Thiết bị / browser | OS · version | Lifecycle | Provider nhận | OS hiển thị | Click | Revoke / A → B |
| --- | --- | --- | --- | --- | --- | --- |
| Chrome desktop | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| Edge desktop | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| Firefox desktop | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| Safari macOS | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| Android browser | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| iOS Home Screen | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
| iPadOS Home Screen | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` | `NOT_RUN` |
