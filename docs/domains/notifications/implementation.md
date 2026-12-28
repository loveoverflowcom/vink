# Thông báo (Notifications v1) — Truy vết SSOT, hiện trạng và bàn giao `#345`

[PRD §16](../../product/requirements.md#16-thông-báo-cộng-đồng-và-danh-sách-thấm-công-khai-notifications-v1)
sở hữu các yêu cầu sản phẩm `NOTIF-01..10`.
[Đặc tả miền & UX bằng chữ](architecture.md) sở hữu ranh giới miền, Event Inventory
v1 và hành vi người dùng cho chuông, inbox, quyết định riêng và danh sách người **Thấm** công khai.
[Hợp đồng sự kiện & Gateway v1](../../../services/vink-app/contracts/http/v1/notifications.md) sở hữu
ngữ nghĩa envelope, receipt/ACK, snapshot/version, cursor, lỗi và bộ ví dụ JSON dùng được ngoài Web.
Tài liệu này giữ ánh xạ và bằng chứng tối thiểu theo lát triển khai. Tra hiệu lực ở [README miền](README.md), hợp đồng ở owner nêu trên. Các kết quả theo PR phía dưới là lịch sử theo SHA, không phải chứng nhận toàn miền ở HEAD.

Bảng truy vết và bàn giao #345 (§1–§5): [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/notifications/implementation.md#3-bảng-truy-vết-đầy-đủ-ac-01).

### Hợp đồng đích Web cho quyết định tác phẩm (#477)

Hợp đồng đích phải giữ WorkId, RevisionId và decision version. Tra [Publication/Author Web](../publication/author-web.md) và [Gateway contract](../../../services/vink-app/contracts/http/v1/notifications.md) cho URL và quyền hiện hành. [URL và caller tại #477/#486](https://github.com/loveoverflowcom/vink/blob/c066e8904cd51babb615e21ea0570edee37617aa/docs/domains/notifications/implementation.md#L130-L138) là lịch sử, không sao chép làm route mới.

## 6. Hiện trạng `#346`: producer, outbox và relay phía App

Nhánh `feat/346-notification-producers-relay` (gốc `develop@ab5ecaf`). Bốn chiều trạng thái:

| Chiều | Ghi nhận |
| --- | --- |
| Sản phẩm | `PRODUCT_CONFIRMED` trong brief `#305` R3; `VDR-NOTIFICATIONS@r1` vẫn `PENDING`. |
| Kiến trúc | `T-01 / CHOICE-15 = A` và `T-02 / CHOICE-16 = A` là lựa chọn kỹ thuật của `#346` (§6.1–6.2), mức `DESIGN_PROPOSED`; không làm `VDR-NOTIFICATIONS-CONTRACT@r1` thành `ACCEPTED`. |
| Triển khai | `persistence-api`: producer trong giao dịch nguồn, outbox `notification_events`/`notification_deliveries`, kích hoạt theo epoch, relay ACK có fence (thư viện `vink_worker::notification_relay`), lệnh vận hành `vink-app notifications …`. Relay chạy trong `vink-worker` khi cấu hình socket ingest của `#347` (§7; không cấu hình thì log `notification_relay = "no_transport"`). |
| Bằng chứng | Unit domain (`domain::notification::tests`, 12 ca, gồm hai digest ví dụ của hợp đồng §3 khớp từng byte) và PostgreSQL thật (`tests/postgres/notification.rs`, 15 ca) với receiver fixture. Hai process/hai DB: `NOT_RUN` (chờ `#347`). |

### 6.1. `T-01 / CHOICE-15`: chọn A — mở rộng nền outbox hiện có

Producer dùng chung vòng đời thuần của outbox Discussion (`domain::discussion::outbox`: claim
generation là fence, lease chỉ là đồng hồ sống, backoff có trần, hạn chót, requeue chỉ cho dead
letter) nhưng ghi vào bảng riêng `notification_events` + `notification_deliveries` của App.
Không sửa `discussion_events` vì bảng đó buộc `comment_id NOT NULL` + FK và `EffectHandler` chạy
trong giao dịch, cấm mạng; đổi giả định đó phải kiểm lại hai consumer `admission_shadow.v1` và
`operator_post_review.v1`. Phương án B (outbox từng owner) phải đối soát bốn nguồn. Đối chiếu bằng:

- **Rollback/no-op:** `emit` chạy trong giao dịch nguồn sau mọi lock của path; lỗi enqueue làm
  rollback mutation (`an_enqueue_failure_rolls_the_decision_back`); chuyển trạng thái không đổi,
  stale hay replay không ghi gì (unit + PG).
- **Cutover tại commit:** `notification_activation` (một dòng). Producer đọc `FOR KEY SHARE`, lệnh
  `activate|deactivate` khóa `FOR UPDATE`, nên mỗi giao dịch commit trọn trước hoặc trọn sau mốc.
  Bảng khởi tạo ở trạng thái tắt; mỗi lần bật mở epoch mới; không backfill. Trên schema trước
  migration `20261127000000` (chỉ gặp ở test dựng schema theo mốc), thiếu bảng được coi là "chưa
  từng bật".

Mỗi sự kiện lưu envelope chuẩn hóa (không có `payload_digest`) và SHA-256 của nó, ghi một lần ở
producer; mọi lần gửi và replay dùng đúng chuỗi đó. `dedup_key` (loại, phạm vi, `source_order`, và
actor với Thấm) bảo đảm một nghĩa vụ cho một chuyển trạng thái.

### 6.2. `T-02 / CHOICE-16`: chọn A — relay là vòng lặp của worker App

`NotificationRelay::run_once`: claim ngắn (`FOR UPDATE SKIP LOCKED`, generation + 1, lease) rồi
commit → gửi một lô qua port `NotificationSink` ngoài mọi giao dịch App, timeout ngắn hơn lease →
ghi từng kết quả trong giao dịch khóa delivery và kiểm generation. `applied`/`already_applied` →
`succeeded`; `payload_mismatch`, `rejected_invalid` → dead letter chờ vận hành;
`transient_unavailable`, lỗi transport, timeout, thiếu kết quả → retry có backoff, hết lượt/hạn →
dead letter. Một lời gọi mỗi relay, tối đa 100 sự kiện; nhiều process an toàn nhờ `SKIP LOCKED`
và fence. Dừng: ngừng claim, chờ `drain`, lô bỏ dở không ghi gì và lease tự hết hạn. Chọn A vì
cùng pool/giám sát với outbox hiện có; tách binary (B) khi `#347` đo được backlog/restart cần cô lập.

### 6.3. Điểm phát trong giao dịch nguồn

| Sự kiện | Seam | Quy tắc đã cài |
| --- | --- | --- |
| `comment.root.approved` / `comment.reply.approved` | `persistence::discussion::moderate_comment` (Approve) | Khóa `publications FOR SHARE` sau khóa bình luận, trước standing fence; chỉ phát khi non-public → public và bài đọc được tại commit. Root → chủ bài; reply → tác giả đích trực tiếp (nếu còn hàng) + tác giả root; loại actor, dedup, sắp UUID tăng dần. |
| `comment.moderation.adverse` | `moderate_comment` (Reject/Remove) | Gửi người viết, `actor_id = null`, `action_required = false`; Rejected → Rejected hay gỡ lặp không phát. |
| `work.moderation.decided` | `moderation_write::write_decision` (mọi đường: `finish_job`, `conclude_case`, `appeals::conclude`, `request_public`) | Chỉ khi kết luận mới `approved`/`rejected` khác kết luận gần nhất của revision (hàng hiện tại + lịch sử). `action_required = true` chỉ với `rejected`. Không lộ người duyệt hay lý do. |
| `work.endorsement.tham.changed` | `persistence::endorsement::set_endorsement` (Work, `Add`/`Remove`) | `source_order = accepted_order`; `first_selection = (version sau ghi == 2)`; `None`, replay, refusal và Hữu ích không phát. |
| `notification.invalidation` (`comment`) | `moderate_comment` (gỡ/từ chối bình luận đã công khai), `remove_own_comment`, `post_review::apply` (Hold) | Không có người nhận; `source_order = moderation_version` mới. |
| `notification.invalidation` (`work`) | `moderation_write::apply_pointer_effect` (Clear), `publication::set_private` | Khi thật sự xóa con trỏ công khai; `source_order` = epoch vừa kết thúc. |
| `notification.invalidation` (`principal`) | `suspend_principal`, `reinstate_principal` | `source_order` = số lần đình chỉ + số lần gỡ đình chỉ. |

### 6.4. Vận hành

`vink-app notifications status | activate <ghi chú> | deactivate <ghi chú> | dead [<limit>] |
requeue <event-uuid> <ghi chú> | replay <since-rfc3339> <ghi chú>`. Kích hoạt, requeue và replay
đều có audit append-only. **Replay horizon** = 30 ngày (`REPLAY_HORIZON_DAYS`): `vink-worker` và
`vink-app maintenance prune` chỉ xóa sự kiện đã ACK quá hạn này; sự kiện còn `ready`/`leased`/`dead`
được giữ. Chỉ bật kích hoạt khi receiver `#347` sẵn sàng. Backout:
[`down.sql`](../../../services/vink-app/migrations-rollback/20261127000000_notification_outbox.down.sql)
từ chối khi còn delivery chưa xong.

### 6.5. Tiêu chí của `#346` theo bằng chứng

| AC | Kết quả ở ranh giới App | Còn chờ |
| --- | --- | --- |
| AC-01 | PASS (unit + PG): root chỉ báo chủ bài, loại self; bảng 7 ca §4.3 B; pending/submitted không phát; duyệt lúc bài không đọc được không phát và tái công khai không bù. | Ca "ẩn" ở PG mô phỏng bằng xóa con trỏ trong SQL; `set_private` thật được dùng ở luồng quyết định tác phẩm nhưng chưa kết hợp với duyệt bình luận. |
| AC-02 | PASS (unit + PG): adverse đúng người viết; P-11 qua evaluator thật + ca người duyệt (approved → rejected, `action_required`); Thấm add/remove/relike với `first_selection`; stale/không đổi không phát. | `Rejected → Approved` qua appeal chỉ có unit; đối soát âm thầm P-02B ở bên nhận (`#347`). |
| AC-03 | PARTIAL: invalidation cho ẩn/rút/gỡ/hold/đình chỉ; envelope chỉ ID/version/mã (kiểm khóa và chuỗi cấm); cutover theo epoch; type quản trị không có producer. | Cutoff sự kiện trễ và horizon ở bên nhận (`#347`); Tác giả xóa bài (`PUB-04/05`) phát invalidation khi con trỏ công khai bị gỡ. |
| AC-04 | PASS (PG): ép lỗi enqueue làm rollback quyết định; nghĩa vụ còn nguyên khi relay dừng và được giao sau restart. | Notification Service dừng thật (`#347`). |
| AC-05 | PASS với receiver fixture: mất ACK, lease hết hạn + ACK trễ của worker cũ, retry/backoff/dead letter, requeue, payload mismatch, replay sau restore. | Hai process/hai DB, transport `T-07`, diễn tập restore lệch mốc với `#347`. |

Lệnh đã chạy (PostgreSQL 17.11 container tạm): `cargo test -p vink-app --lib domain::notification`,
`cargo test -p vink-app --test postgres` (toàn suite). `cargo xtask verify quick` được chạy trước khi
mở PR; CI không chờ theo yêu cầu của chủ dự án.

---

## 7. Hiện trạng `#347`: Notification Service

Phần đầu ở [PR #373](https://github.com/loveoverflowcom/vink/pull/373) (service, DB, transport,
rollup); phần hai trên nhánh `feat/347-notification-recovery` thêm cổng recovery, runbook khôi phục,
diễn tập AC-06 và số đo ngân sách (§7.3, §7.7). Các mục ở §7.6 vẫn mở. Bốn chiều trạng thái:

| Chiều | Ghi nhận |
| --- | --- |
| Sản phẩm | `PRODUCT_CONFIRMED` trong brief `#305` R3; `VDR-NOTIFICATIONS@r1` vẫn `PENDING`. |
| Kiến trúc | `T-07 = A`, `T-03 = B`, `T-04 = A`, `T-05 = A`, `T-08 = A` (§7.1) là lựa chọn kỹ thuật của `#347`, mức `DESIGN_PROPOSED`; không làm `VDR-NOTIFICATIONS-CONTRACT@r1` thành `ACCEPTED`. |
| Triển khai | `persistence-api` + `worker-provider` cục bộ: crate/binary [`vink-notifications`](../../../services/vink-notifications/README.md), DB `vink_notifications` với role migrator/runtime trong [`provision.sh`](../../../services/postgres/provision.sh), dump thứ ba trong [`backup.sh`](../../../infra/production/backup.sh), [hợp đồng socket v1](../../../services/vink-notifications/contracts/rpc/v1/README.md), sink socket của relay ([`notification_transport.rs`](../../../services/vink-worker/src/notification_transport.rs)) mà `vink-worker` chạy khi có `VINK_NOTIFICATIONS_INGEST_SOCKET` + `VINK_NOTIFICATIONS_SERVER_UID` (log `notification_relay = "socket"`, không thì vẫn `"no_transport"`). Compose production có service `notifications` và bước migrate. Client Gateway ở [§8](#8-hiện-trạng-348-gateway-inbox-quyết-định-riêng-và-danh-sách-thấm). |
| Bằng chứng | §7.5. |

### 7.1. Lựa chọn kỹ thuật

- **`T-07 / CHOICE-21 = A` (Unix socket xác minh peer).** Cùng mẫu đã chạy với Identity: HTTP/1.1
  trên Unix socket, service kiểm OS peer user (`SO_PEERCRED`) của từng kết nối, App kiểm ngược UID
  của tiến trình phục vụ. Hai socket cho hai phạm vi (ingest cho relay, inbox cho Gateway); route
  của phạm vi này không tồn tại trên socket kia. Production chạy mọi service cùng UID, nên phạm vi
  được tách bằng mount: chỉ worker thấy socket ingest, chỉ app thấy socket inbox. Phương án B (HTTP
  nội bộ có token/scope) cần thêm secret, rotation và TLS nội bộ mà topology một host hiện tại chưa
  đòi hỏi; chuyển sang B khi service tách host.
- **`T-03 / CHOICE-17 = B` (serialize trên dòng khóa kèm constraint).** Mọi thay đổi của một hộp thư
  (hiệu ứng ingest, Read, Seen, MarkAllRead, đóng nhóm hết hạn) khóa `inboxes(recipient)` trước; partial
  unique index `notification_groups_one_open` giữ tối đa một nhóm mở cho mỗi `group_key` như một
  constraint. Khóa theo người nhận (thô hơn `group_key`) vì Read/expire/append và version của `T-05`
  cùng tranh chấp trên một hộp thư. Hot key là một tác giả nhận nhiều tương tác cùng lúc: các ghi
  của người đó chạy tuần tự; số đo ở §7.7. Count và preview của nhóm được tính bằng một aggregate
  SQL theo cùng luật với `rollup::preview` (test PG đối chiếu hai bên); bản đầu kéo cả membership về
  Rust nên hot key chỉ đạt 46 sự kiện/s.
- **`T-04 / CHOICE-18 = A` (state theo actor+target có thứ tự nguồn).** `tham_marks` giữ trạng thái
  chọn mới nhất của (người nhận, actor, work, revision) cùng `accepted_order`; sự kiện cũ hơn không
  đè sự kiện mới hơn. Chỉ `add` có `first_selection = true`, bài đọc được lúc commit và chưa từng có
  tín hiệu mới tạo tín hiệu (`P-02B`); mọi `add`/`remove` khác chỉ đối soát membership của nhóm mở
  (`P-03A`), về 0 thì nhóm đóng và ẩn. Fact lần đầu là `first_selection` của App (`#346`), không phải
  việc thiếu receipt; dấu chống báo lại vì vậy nằm ở cả hai phía: App giữ suốt đời theo dòng
  `work_endorsements`, service giữ dấu 400 ngày cho thứ tự/replay.
- **`T-05 / CHOICE-19 = A` (version trong transaction serialize theo người nhận).** `inboxes.last_seq`
  tăng khi giữ khóa dòng hộp thư, nên thứ tự số là thứ tự commit; `inbox_snapshot = s<last_seq>`,
  `group_version`/`signal_version` là các giá trị của dãy này. Hai transaction lấy số rồi commit ngược
  không thể xảy ra trong cùng hộp thư. ACK snapshot cũ là no-op; token vượt số đã commit bị từ chối.
- **`T-08 / CHOICE-22 = A` (bảng/index thường + purge theo lô).** Purge mỗi giờ, 1 000 hàng mỗi lệnh,
  theo `expires_at` có index. Hàng `inboxes` không bao giờ bị xóa để dãy số không quay lại (token cũ
  không thể xác nhận tín hiệu mới). Partition chỉ cân nhắc khi số đo dung lượng/WAL/vacuum đòi hỏi.

### 7.2. Nhóm, đóng góp và invalidation

| Loại | `group_key` (`target_key`) | Đếm | Đóng góp |
| --- | --- | --- | --- |
| `comment.root.approved` | `work/{work_id}` | Người khác nhau | Bình luận (`comment_id`) |
| `comment.reply.approved` | `root/{root_id}`, `reply/{reply_target_id}`, hoặc `purged/{comment_id}` khi neo đã mất (§4.3 B) | Người khác nhau | Bình luận |
| `work.endorsement.tham.changed` | `revision/{work_id}/{revision_id}` | Người khác nhau | Revision (một mỗi actor) |
| `work.moderation.decided` | `revision/{work_id}/{revision_id}/{approved\|rejected}` | Quyết định | — |
| `comment.moderation.adverse` | `comment/{comment_id}/{rejected\|removed}` | Quyết định | — |

Invalidation `comment` bỏ đóng góp của bình luận đó khỏi mọi nhóm còn hạn (đã đọc hoặc chưa) và
ghi fence `comment_fences`, nên một lần duyệt cũ hơn đến muộn không phục hồi được. Invalidation
`work` và `principal` chỉ có receipt (`noted`): Gateway kiểm quyền hiện hành ở mỗi lần đọc (`N4`).

### 7.3. Retention, sự kiện muộn và phục hồi

- Nhóm sống tối đa 180 ngày từ `created_at = min(now, occurred_at của sự kiện tạo nhóm)`; cập nhật
  không gia hạn; nhóm hết hạn vô hình và không bao giờ được nhập lại, kể cả trước khi purge.
- Sự kiện xảy ra quá 30 ngày (`late_event_cutoff`, bằng replay horizon của App) chỉ có receipt và
  đối soát, không tạo/hồi sinh nhóm.
- Receipt và fence 45 ngày, dấu Thấm 400 ngày, câu trả lời lệnh ACK 7 ngày.
- **Recovery horizon:** 30 ngày, bằng replay horizon của App (`REPLAY_HORIZON_DAYS`): App chỉ xóa sự
  kiện đã ACK quá 30 ngày, nên mọi sự kiện trong cửa sổ này phát lại được bằng
  `vink-app notifications replay <since> <ghi chú>`. Backup giữ 7 bộ hằng ngày, đều nằm trong horizon.
- **Bất biến khôi phục:** Notification không bao giờ được phục vụ khi đi trước App. `backup.sh` dump
  `vink_notifications` **trước** `vink`, nên restore cùng một bộ luôn để Notification ở mốc bằng hoặc
  sớm hơn App; replay lấp khoảng giữa. Sự kiện App đã mất không bao giờ còn hiệu ứng trong inbox.
- **Cổng recovery:** `vink-notifications maintenance recovery begin|end <ghi chú>` (audit append-only).
  Khi đóng, socket inbox trả `503 recovering` cho mọi lời gọi; ingest vẫn mở để replay chạy; readiness
  báo `checks.recovery`. `pg_restore` đưa cổng về trạng thái lúc dump, nên runbook đóng lại ngay sau
  restore, trước khi `serve` chạy.

| Sự cố | Làm gì | RPO / RTO |
| --- | --- | --- |
| Process `vink-notifications` chết (kill, OOM, restart) | Service manager khởi động lại; relay retry, lease hết hạn thì worker khác nhận | Không mất sự kiện; trễ bằng thời gian restart + backoff relay (≤ 10 s đầu, lease 30 s nếu worker cũng chết) |
| Chỉ DB `vink_notifications` hỏng | Dừng service → `pg_restore` bộ gần nhất → `recovery begin` → `serve` → `vink-app notifications replay <mốc dump − biên>` → chờ backlog App về 0 → `recovery end` | Sự kiện: 0 trong horizon. Seen/Read sau mốc dump mất (nhóm hiện lại chưa đọc); nhóm tạo lại giữ tuổi từ sự kiện gốc |
| Chỉ DB `vink` (App) restore lùi | `recovery begin` → dừng worker → `vink-app recovery export` nếu DB App cũ còn mở → restore App → dừng service → restore `vink_notifications` **cùng bộ** (dump trước App) → `recovery begin` → `vink-app recovery reapply` + `open reapplied` (hoặc `open physical`) → `serve` + worker → replay từ mốc dump Notification → chờ backlog về 0 → `recovery end` | App mất writes sau mốc dump của App (RPO App = chu kỳ backup); không có nguồn receipt xóa mới hơn thì [hàng rào App](../publication/implementation.md#hàng-rào-khôi-phục) giữ đóng; inbox khớp đúng App sau đối soát |
| Mất cả instance PostgreSQL | Restore ba DB từ cùng bộ, rồi như dòng trên | Như dòng trên cho cả ba owner |

### 7.4. Vận hành

`vink-notifications serve|migrate|maintenance purge|maintenance status|maintenance recovery begin|end`
([README](../../../services/vink-notifications/README.md)).
Thứ tự bật: provision → `vink-notifications migrate` → `serve` → cấu hình relay trong `vink-worker`
→ chỉ sau đó `vink-app notifications activate` (`#346`). Backout:
[`down.sql`](../../../services/vink-notifications/migrations-rollback/20261128000000_notification_inbox.down.sql)
từ chối khi còn nhóm trong hạn; backout cổng recovery từ chối khi cổng đang đóng. Dừng relay trước,
nghĩa vụ App nằm chờ và được gửi lại sau khi migrate tiến.

### 7.5. Tiêu chí của `#347` theo bằng chứng

| AC | Kết quả | Còn chờ |
| --- | --- | --- |
| AC-01 | PASS phần service/DB/role/caller: binary riêng, DB riêng, role migrator/runtime qua `provision.sh`; runtime không DDL/TEMP; kết nối chéo giữa App/Identity/Notification bị từ chối; migrate bằng runtime thoát 1; socket sai/thiếu caller `401`, route sai phạm vi `404`; type quản trị bị từ chối và không lưu (lane `verify postgres`). Client Gateway có từ [PR #391](https://github.com/loveoverflowcom/vink/pull/391) (§8). | Image OCI/compose production: ngoài phạm vi lượt này theo yêu cầu chủ dự án. |
| AC-02 | PASS (PG + hai process): receipt + hiệu ứng một transaction; mất ACK → `already_applied`; payload mismatch không ghi; cùng event hai relay một hiệu ứng; 12 writer đồng thời một nhóm mở; Read đua append không tạo hai nhóm mở; event sau Read tạo nhóm mới; đếm actor khác nhau, preview ≤ 3 mới nhất (aggregate SQL đối chiếu `rollup::preview` qua 30 sự kiện). `kill -9` service rồi worker dưới tải 400 sự kiện: đúng 400 receipt và 400 thành viên; 65 sự kiện trả `already_applied` vì đã commit trước khi mất ACK. | Rollback có fault injection giữa chừng chỉ kiểm gián tiếp (lỗi database rollback cả sự kiện). |
| AC-03 | PASS (PG): Thấm báo một lần; unlike giảm count/bù preview cả trong lẫn ngoài 3 tên; về 0 ẩn nhóm; relike âm thầm; nhóm đã Read giữ lịch sử; Remove trước Add cũ không đánh thức; relike sau purge 181 ngày vẫn im lặng. | Relike sau restore Notification thiếu dấu: chỉ dựa vào `first_selection` của App (thiết kế); diễn tập restore dùng sự kiện duyệt nhận xét, chưa có ca Thấm riêng. |
| AC-04 | PASS (PG + route): badge đếm nhóm chưa Seen; Seen theo snapshot, ACK cũ no-op, token tương lai `422`; Read theo phiên bản giữ tín hiệu mới; hai tab; MarkAllRead chỉ tới snapshot; cùng khóa khác lệnh `422`. Service trả `fresh`, `503 dependency_unavailable` hoặc `503 recovering`, không bao giờ `0` thay lỗi. | `stale` thuộc Gateway (§8.2); kiểm qua process thật ở `#348` AC-06. Đo hội tụ dưới backlog production. |
| AC-05 | PASS (PG, clock điều khiển): 180 ngày không gia hạn, ngày 181 tạo nhóm mới, purge xóa nhóm+membership, giữ dấu Thấm; sự kiện muộn không hiện. Purge 50 000 nhóm hết hạn kèm 150 000 thành viên: ≥ 24 000 nhóm/s, WAL khoảng 11–12 MiB (§7.7). | Số đo trên phần cứng production. |
| AC-06 | PASS ở máy phát triển (lane `verify postgres`, hai process và hai DB thật): backout migration trên bản sao (từ chối khi còn nhóm trong hạn, sạch sau purge, migrate tiến lại); `kill -9` service và worker (dòng AC-02); Notification restore lùi sau mốc App đã ACK: cổng recovery đóng, inbox `503 recovering`, replay đưa projection về **đúng** bản trước sự cố, 500 sự kiện trả `already_applied`; App restore lùi sau Notification: restore Notification từ dump sớm hơn **cùng bộ**, replay, 50 sự kiện App đã mất không còn hiệu ứng. Recovery horizon và RPO/RTO theo loại sự cố (riêng process, riêng DB Notification, riêng DB App, mất cả instance) ở §7.3. Workload hot key, plan, dung lượng, WAL, purge và ngân sách ở §7.7; relay xả 500 sự kiện trong 6,84 s (73 sự kiện/s đầu-cuối). | Số đo production và WAL/purge lag dưới tải liên tục. Mất cả instance chưa diễn tập riêng: quy trình là restore ba DB cùng bộ rồi như ca App lùi mốc (ca đó đã diễn tập; restore từng DB đã có ở `verify-backup`). |

Lệnh phần đầu chạy trên `e58dbff` (đã merge `develop@c8db486`), giữ làm lịch sử: `cargo test
--locked --workspace --lib --bins`, `cargo clippy --locked --workspace --all-targets -- -D warnings`,
`cargo xtask verify quick` (13/13) và `RUST_TEST_THREADS=4 cargo xtask verify postgres` (36/36) đều
PASS; chi tiết ở [PR #373](https://github.com/loveoverflowcom/vink/pull/373).

Lệnh phần hai chạy trên `develop@e60593c` cộng thay đổi của nhánh, PostgreSQL 17.11 container tạm,
mỗi lệnh trong scope `systemd-run` `MemoryMax=8G` với `CARGO_BUILD_JOBS=6`:

- `cargo clippy --locked -p vink-notifications --all-targets -- -D warnings`: PASS.
- `cargo test --locked -p vink-notifications --test postgres`: PASS 26, 2 bỏ qua (phép đo ngân sách).
- `cargo test --locked -p vink-notifications --test postgres budget:: -- --ignored --nocapture
  --test-threads=1`: PASS 2/2 (lượt 3 ở §7.7).
- `RUST_TEST_THREADS=4 cargo xtask verify postgres`: PASS 40/40 bước (App 290, Identity 55,
  Notifications 26 test PostgreSQL; provisioning bốn owner; relay hai process; bốn diễn tập AC-06;
  backup/restore).
- `cargo xtask verify quick`: lượt đầu FAIL ở unit test `http::tests::batches_and_paths_are_bounded_before_any_database_call`
  vì cổng recovery là middleware đọc DB trước khi kiểm path (request sai dạng thành `503`). Cổng
  chuyển vào handler sau bước kiểm request; lượt lại PASS 13/13. Sau bản sửa, test PostgreSQL và
  clippy của service chạy lại đạt; `verify postgres` chạy lại ở nhánh `#348` xếp chồng (§8.5).

### 7.6. Còn mở

- Đường đóng gói OCI và Compose cho Notifications đã có trong [runbook production](../../../infra/production/README.md#bổ-sung-notifications-vào-release-ba-image-đang-chạy). Kích hoạt trên VPS thuộc lượt triển khai riêng.
- ~~Client inbox của Gateway và badge `stale` (`#348`)~~: xem §8 (Gateway lọc nhóm theo quyền hiện
  hành, gồm tác phẩm ẩn và principal đình chỉ; invalidation `work`/`principal` không đổi projection).
- Số đo trên phần cứng production và WAL/purge lag dưới tải liên tục; số ở §7.7 là máy phát triển.
- `admin.notice.reserved` vẫn `TYPE_ONLY_NOW`: bị từ chối ở ingest, không có bảng hay route gửi.

### 7.7. Ngân sách và số đo

Đo bằng các test `#[ignore]` trong
[`tests/postgres/budget.rs`](../../../services/vink-notifications/tests/postgres/budget.rs) (chạy tay:
`cargo test -p vink-notifications --test postgres budget:: -- --ignored --nocapture --test-threads=1`),
máy phát triển dùng chung 22 CPU, PostgreSQL 17.11 trong container, cấu hình mặc định. Lượt 1–2
chạy liên tiếp trước rebase; lượt 3 chạy sau rebase lên `develop@e60593c`. Ngân sách là lựa chọn kỹ
thuật (`DESIGN_PROPOSED`) và được assert trong chính test đo.

| Phép đo | Lượt 1 | Lượt 2 | Lượt 3 (`e60593c`) | Ngân sách |
| --- | --- | --- | --- | --- |
| Ingest rải đều (2 000 sự kiện, 200 hộp thư, 8 writer) | 794/s, p50 7,8 ms, p99 27,9 ms | 623/s, p50 10,1 ms, p99 24,9 ms | 499/s, p50 8,2 ms, p99 189 ms | ≥ 200/s, p99 ≤ 250 ms |
| Hot key (2 000 Thấm đầu tiên vào một nhóm, 8 writer) | 143/s, p50 41,3 ms, p99 212 ms | 147/s, p50 49,1 ms, p99 164 ms | 119/s, p50 49,5 ms, p99 432 ms | ≥ 100/s, p99 ≤ 500 ms |
| WAL mỗi sự kiện có tín hiệu | 2,2 KiB (rải), 2,6 KiB (hot) | như trên | 2,1 KiB (rải), 2,5 KiB (hot) | ≤ 8 KiB |
| Dung lượng mỗi nhóm có 3 thành viên (bảng + index) | 1 273 B (110 000 nhóm: nhóm 61,5 MiB, thành viên 72,1 MiB) | 1 280 B | 1 284 B (nhóm 61,8 MiB, thành viên 72,9 MiB) | ≤ 4 KiB |
| Badge count, hộp thư 10 000 nhóm / 100 nhóm (`EXPLAIN ANALYZE`, Index Scan `notification_groups_inbox`) | 4,99 ms / 0,12 ms | 3,30 ms / 0,20 ms | 3,97 ms / 0,15 ms | ≤ 50 ms / ≤ 5 ms |
| Trang đầu, hộp thư 10 000 nhóm (Index Scan + Incremental Sort, 5 buffer) | 0,12 ms | 0,10 ms | 0,15 ms | ≤ 20 ms |
| Purge 50 000 nhóm hết hạn kèm 150 000 thành viên, lô 1 000 | 24 596 nhóm/s, WAL 11,0 MiB | 28 548 nhóm/s, WAL 11,0 MiB | 25 793 nhóm/s, WAL 11,9 MiB | ≥ 2 000 nhóm/s |

Diễn giải: hot key bị giới hạn bởi khóa hộp thư (`T-03`) và aggregate membership O(n) mỗi lần cập
nhật nhóm; 140+ tín hiệu/s vào **một** tác giả vượt xa tải dự kiến của Vink, nên chưa cần partition
hay đếm tăng dần. Purge một lần mỗi giờ với 100 000 dòng/lượt tối đa (100 lô × 1 000) có biên lớn.
Độ trễ đuôi dao động theo tải của máy dùng chung: p99 lượt 3 (189 ms rải, 432 ms hot key) vẫn trong
ngân sách nhưng sát trần hot key, nên số production phải đo lại trước khi coi ngân sách là đủ.

---

### Kết luận yêu cầu xem xét lại (#732)

Một event `work.moderation.decided` cho phiên bản kết luận của mỗi hồ sơ được giữ nguyên hoặc đảo.
Reaffirmation cùng verdict ngoài appeal vẫn im lặng. Nhóm từ chối chưa đọc có thể nhận thêm đúng một
mục. Đích và cờ hành động theo source order cao nhất. Gateway dùng phép nối theo lịch sử quyết định
để phân biệt kết luận và chỉ nối dữ liệu đọc riêng của tác giả. Receiver giữ envelope v1, không phát bù
kết luận trước thay đổi, giữ cutoff và retention hiện hành. Biên nhận nộp hồ sơ không xuất hiện trong inbox.

`cargo xtask verify postgres notifications --filter ingest::` đạt 14 kiểm tra,
gồm replay và giao ngược thứ tự. Chrome `evaluator-message` ở
`81c3f22f8064902f80a87e535dc7da5b3221878c` kiểm outbox trước lúc restart và relay
ACK thật sau restart. Khi thông báo bác gốc còn chưa đọc, DB receiver ghi một
receipt kết luận và đúng một mục mới trong cùng nhóm. Đích mở hồ sơ giữ nguyên,
phiên bản kết luận thắng và cờ Cần xử lý tắt. Hai ca đảo thêm đúng một mục cho mỗi
kết luận, gồm ca có ý định công khai mới hơn. [Lệnh và bằng chứng PR #757](https://github.com/loveoverflowcom/vink/pull/757)

## 8. Hiện trạng `#348`: Gateway inbox, quyết định riêng và danh sách Thấm

Phần chính ở [PR #391](https://github.com/loveoverflowcom/vink/pull/391); phần cuối trên nhánh
`test/348-gateway-hai-process` (xếp chồng trên `#347` phần hai) thêm kịch bản process thật trong
`verify postgres` và test đối chiếu fixture (§8.5). Bốn chiều trạng thái:

| Chiều | Ghi nhận |
| --- | --- |
| Sản phẩm | `PRODUCT_CONFIRMED` trong brief `#305` R3 và quyết định 20/11/2026 về trích đoạn/Ưng (`#365`); [VDR-NOTIFICATIONS@r1](../../decisions/proposals/notifications/VDR-NOTIFICATIONS.r1.toml) và [VDR-NOTIFICATIONS@r2](../../decisions/proposals/notifications/VDR-NOTIFICATIONS.r2.toml) giữ `PENDING`. |
| Kiến trúc | `T-06 / CHOICE-20 = A` (§8.1), độ dài trích đoạn 140 grapheme, MAC token theo phiên, `cursor_key` của danh sách Thấm và hợp đồng Ưng (`#365`) ghi ở [VDR-NOTIFICATIONS-CONTRACT@r2](../../decisions/proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r2.toml) (`PENDING`, mức `DESIGN_PROPOSED`). |
| Triển khai | `persistence-api`: client socket inbox (`notification_inbox.rs`), lõi thuần `domain::notification_inbox`, đọc lô `persistence::notification_reads`, route `http::notifications` ([hợp đồng §2.8](../../../services/vink-app/contracts/http/v1/notifications.md#28-route-gateway-đã-triển-khai-348), [fixture JSON](../../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json)), seam `contributions` của service ([RPC §3](../../../services/vink-notifications/contracts/rpc/v1/README.md#3-inbox-socket-inbox)), migration `20261201000000_public_endorser_list`. Ưng (`#365`): §9; UI thuộc `#364`. |
| Bằng chứng | §8.3, §8.5. |

### 8.1. `T-06 / CHOICE-20 = A`

Gateway quét ứng viên có giới hạn từ service, kiểm quyền/hydrate theo lô ở App rồi trả continuation
hữu hạn. Số đo (test PostgreSQL, fake service đếm lời gọi): một trang inbox tốn tối đa 3 lời gọi
service × 50 nhóm và 5 truy vấn App mỗi lô (works, comments, tựa revision của quyết định, quyết định
bình luận, danh tính công khai), không phụ thuộc số nhóm; 160 nhóm bị lọc trên 1 nhóm hợp lệ cho trang
đầu rỗng với `filtered_page_scan_bound` sau đúng 3 lời gọi, trang sau trả nhóm hợp lệ. Count: một lời
gọi `count` của service khi bằng 0; nếu không, tối đa 2 lô; vượt thì `count_is_lower_bound`. Chọn A vì
service đã bỏ đóng góp bình luận khi invalidation tới; phần còn lọc ở Gateway là theo tác phẩm/epoch
và quyền sở hữu, nên mật độ ứng viên hợp lệ thường cao. Chuyển sang B (projection eligibility) khi số
đo thật cho thấy tỉ lệ trang `filtered_page_scan_bound` hoặc độ trễ count vượt ngân sách.

Danh sách Thấm công khai với 20 000 hàng (18 000 đang chọn) trên một revision: `EXPLAIN (ANALYZE,
BUFFERS)` là index scan dừng sau 51 hàng, 417 buffer, khoảng 0,5 ms, không có seq scan.

### 8.2. Hạn và giới hạn công bố

| Hạn | Giá trị |
| --- | --- |
| `max_staleness_seconds` của badge `stale` | 60 (bộ nhớ trong tiến trình App, theo principal, tối đa 10 000 mục) |
| Lời gọi service | 2,5 s mỗi lời gọi (service tự cắt ở 5 s) |
| Trang inbox | `limit` 1..50 (mặc định 20), tối đa 3 lô × 50 ứng viên |
| Count | tối đa 2 lô × 50 nhóm chưa Seen |
| Đóng góp mỗi nhóm bình luận | 16 mới nhất + tổng số |
| Trích đoạn | 140 extended grapheme cluster sau NFC và gộp khoảng trắng |
| Danh sách Thấm | `limit` 1..50 (mặc định 20) |

### 8.3. Tiêu chí của `#348` theo bằng chứng

| AC | Kết quả | Còn chờ |
| --- | --- | --- |
| AC-01 | PASS (PG + route): chủ inbox lấy từ phiên; khách `401` trước mọi lời gọi; thiếu `Origin` `403`; principal đình chỉ `403 principal_suspended`, service không nhận lệnh; token của phiên/principal khác `422`; chưa cấu hình socket `503`; danh sách Thấm đọc được không cần phiên. | Kiểm qua Identity thật (fixture `HeaderIdentity`); browser A → B → A thuộc `#364`. |
| AC-02 | PASS (PG + route): count theo quyền, `fresh`/`stale` có hạn/`503`, không `0` giả; Seen/Read/MarkAllRead chuyển đúng snapshot/version đã xác thực; count bằng 0 không quét inbox. Ngữ nghĩa ACK cũ/hai tab/mark-all ở service: test PG của `#347`. | Đo polling dưới backlog thật và độ trễ hội tụ. |
| AC-03 | PASS (unit + PG): lọc theo tác phẩm/epoch/chủ sở hữu; chọn lại đóng góp hợp lệ khi bình luận mới nhất bị gỡ/giữ; nhóm không còn đóng góp bị ẩn; trang bị lọc dày có continuation hữu hạn; không lộ thân, tên hoặc `PrincipalId`. | Nhóm đổi vị trí chỉ được lập luận theo keyset (không lặp, hiện ở đầu khi tải lại), chưa có test riêng; mở đích là route Reader hiện có. |
| AC-04 | PASS (PG + route): chi tiết quyết định bình luận đúng người viết, đúng version, `comment_body = null` khi đã gỡ, không lộ người duyệt; chủ tác phẩm và người khác `404`; quyết định tác phẩm chỉ chủ đọc. | Chuỗi duyệt → bác → kháng nghị duyệt lại qua route chưa có test riêng (`is_current` có trong SQL). |
| AC-05 | PASS (PG + route): khách đọc đủ thành viên qua nhiều trang (> 3), bỏ Thấm giữa trang, `304`, đổi revision `409`/trang đầu revision cũ `404`, bài không công khai `404`; nguồn là `work_endorsements`, không phụ thuộc inbox. | — |
| AC-06 | PASS: [fixture JSON](../../../services/vink-app/contracts/http/v1/fixtures/notifications-gateway.json) được unit test đối chiếu từng trường với output runtime (item, request Seen/Read) bằng client ngoài Leptos/DOM; nhịp polling 30–60 s, ẩn/offline, backoff/resume và đổi phiên A → B → A ở [hợp đồng §2.7](../../../services/vink-app/contracts/http/v1/notifications.md#27-hợp-đồng-hành-vi-client-polling-ẩnoffline--đổi-tài-khoản-bàn-giao-348--web); chuỗi duyệt → giao → inbox → ACK → rút quyền chạy qua process thật (§8.5). | Browser (AC-17) thuộc `#364`; native ngoài phạm vi. |

`#365`: AC-01/02 phần Gateway PASS (trích đoạn, cắt theo grapheme, các ca gỡ/hold/ẩn/mất quyền và
lùi về đóng góp hợp lệ); PRD `NOTIF-07` đã cập nhật. Còn lại: proposal VDR cho trích đoạn (AC-03) và
thông báo Ưng (AC-04..06) — xem §9.

Lệnh đã chạy (PostgreSQL 17.11 container tạm, scope `systemd-run` 6/8 GiB, `CARGO_BUILD_JOBS=6`):
`cargo test -p vink-app --lib` (unit mới), `cargo test -p vink-app --test postgres`,
`cargo test -p vink-notifications --test postgres`, `cargo clippy -p vink-app -p vink-notifications
--all-targets -- -D warnings`. Kết quả từng lượt nằm trong mô tả PR.

### 8.4. Còn mở

- ~~Kiểm thử hai process thật trong `cargo xtask verify postgres`~~: §8.5.
- Signoff của `VDR-NOTIFICATIONS@r2` (trích đoạn, Ưng); runtime Ưng ở §9.
- Bộ nhớ count `stale` là theo tiến trình; nhiều replica App sẽ có bộ nhớ riêng.
- Kịch bản process thật dùng fixture danh tính loopback (`VINK_DEV_PRINCIPAL`), không đi qua
  Identity; đăng nhập thật qua Identity đã có ở bước identity của cùng lane.

### 8.5. Gateway qua process thật (`verify postgres`)

Bước “App Gateway ↔ Notification Service, real processes” trong
[`xtask/src/notifications/gateway.rs`](../../../xtask/src/notifications/gateway.rs) chạy trên database
App và Notification đã provision của lane, với role runtime thật:

- **Process:** `vink-notifications serve` (socket ingest + inbox, peer-uid), `vink-worker` (relay qua
  socket ingest) và bốn `vink-app serve-api` (chủ bài, hai bạn đọc, kiểm duyệt viên), mỗi process
  một principal qua `VINK_DEV_PRINCIPAL` (profile `local`, chỉ loopback) và đọc socket inbox thật.
  Gateway vẫn đòi cookie phiên vì token gắn theo phiên.
- **Dữ liệu:** `vink-app dev-seed`, `moderator grant` và `notifications activate` bằng CLI vận hành;
  mọi tín hiệu xuất phát từ commit nghiệp vụ qua HTTP (Thấm, gửi nhận xét, kiểm duyệt duyệt/gỡ, chủ
  bài chuyển riêng tư), không chèn sự kiện tay.
- **Kịch bản:** khách `401`, thiếu `Origin` `403`, hộp thư rỗng là `fresh` 0 → Thấm + hai nhận xét
  được duyệt → badge 2 → danh sách hydrate (nhóm nhận xét 2 người, trích đoạn của nhận xét mới nhất,
  nhan đề, không lộ `PrincipalId`) → Seen → badge 0 → Read nhóm Thấm → Thấm của người thứ hai mở
  nhóm mới (nhóm đã đọc giữ lịch sử) → **cổng recovery đóng:** danh sách `503`, badge `stale` giữ số
  1 (không về 0), principal chưa có số nhớ `503`, ACK `503` → mở cổng, badge `fresh` 1 → danh sách
  Thấm công khai cho khách → MarkAllRead → gỡ một nhận xét: nhóm còn 1 người và trích đoạn lùi về
  nhận xét hợp lệ, người viết nhận quyết định bất lợi → chủ bài chuyển riêng tư: danh sách rỗng →
  principal bị đình chỉ: Seen `403 principal_suspended`, badge của họ không đổi → mọi delivery App
  `succeeded`; log không có thân nhận xét hay ID bạn đọc.

Kết quả: lượt đầu FAIL ở kiểm cuối (`2/1010` delivery chưa `succeeded`): hai invalidation do
chính lệnh chuyển riêng tư và đình chỉ sinh ra chưa kịp giao lúc đếm; kiểm được đổi thành chờ backlog
về 0 trong hạn 60 s. Lượt lại `RUST_TEST_THREADS=4 cargo xtask verify postgres` PASS 41/41 bước (App
290, Identity 55, Notifications 26 test PostgreSQL; bốn diễn tập `#347`; bước Gateway; backup/restore),
mỗi lệnh trong scope `systemd-run` `MemoryMax=8G`, `CARGO_BUILD_JOBS=6`, PostgreSQL 17.11 container tạm.
Test đối chiếu fixture: `cargo test -p vink-app --lib http::notifications` PASS 4/4.

---

## 9. Hiện trạng `#365`: thông báo Ưng nhận xét

Nhánh `feat/365-thong-bao-ung`. Phần trích đoạn (AC-01..03) đã có ở
[PR #391](https://github.com/loveoverflowcom/vink/pull/391) và
[PR #390](https://github.com/loveoverflowcom/vink/pull/390). Bốn chiều trạng thái:

| Chiều | Ghi nhận |
| --- | --- |
| Sản phẩm | `PRODUCT_CONFIRMED` theo lời chủ sản phẩm ngày 20/11/2026 (“Có, báo Ưng”); bản ghi [VDR-NOTIFICATIONS@r2](../../decisions/proposals/notifications/VDR-NOTIFICATIONS.r2.toml) vẫn `PENDING` chờ signoff đúng revision/SHA-256. |
| Kiến trúc | Tên loại, đích `work_comment_endorsement`, khóa nhóm `ung/{comment_id}`, bảng dấu riêng `ung_marks` và việc không trả trích đoạn cho dòng Ưng: `DESIGN_PROPOSED` ([VDR-NOTIFICATIONS-CONTRACT@r2](../../decisions/proposals/notifications/VDR-NOTIFICATIONS-CONTRACT.r2.toml), `PENDING`). |
| Triển khai | `persistence-api` + `worker-provider`: producer trong `persistence::endorsement::set_endorsement` (App migration `20261203000000_comment_ung_notification` mở rộng CHECK `event_type`), lõi thuần `domain::notification::ung_changed`; service: envelope/rollup/`ung_marks` (migration `20261202000000_comment_ung` của `vink_notifications`), cùng bước P-02B/P-03A với Thấm; Gateway: `GroupKind::Ung`, `summary.kind = comment_ung_rollup`. UI thuộc `#364`. |
| Bằng chứng | §9.1. |

Hai migration nằm ở hai database khác nhau (`vink` và `vink_notifications`), mỗi bên có lịch sử
`_sqlx_migrations` riêng; số `20261203000000` của App được chọn khác `20261202000000` của service
để tránh nhầm khi đọc runbook. Backout service từ chối khi còn nhóm Ưng trong hạn; backout App từ
chối khi đã có sự kiện Ưng.

### 9.1. Tiêu chí `#365` AC-04..06 theo bằng chứng

| AC | Kết quả | Còn chờ |
| --- | --- | --- |
| AC-04 | PASS (unit + PG): `domain::notification::ung_changed` phát `add`/`remove`, `first_selection` từ hàng giữ lại, loại self; producer trong `set_endorsement` cùng transaction (test PG App: chọn → cùng trạng thái không nợ → bỏ → chọn lại; replay không nợ thêm; người viết tự Ưng bị từ chối, không nợ); PRD `NOTIF-01/05`, hợp đồng §1.1/§2.4 và đặc tả miền cập nhật. | — |
| AC-05 | PASS (PG service): một nhóm cho mỗi `(người viết, comment_id)`; báo một lần mỗi actor + nhận xét kể cả sau bỏ/chọn lại; bỏ Ưng trước Read trừ đóng góp, về 0 ẩn nhóm; sau Read Ưng lại im lặng, người mới mở nhóm mới; sự kiện cũ hơn không đè, sự kiện muộn không báo; dấu purge theo hạn 400 ngày. Gateway (PG + unit): chỉ người viết thấy, nhận xét bị gỡ/hold hoặc tác phẩm không đọc được/khác epoch thì ẩn; đích `work_comment_endorsement`. | — |
| AC-06 | PASS phần runtime: process thật trong `verify postgres` (Ưng của bạn đọc A trên nhận xét của B tới hộp thư B, không tới chủ bài; gỡ nhận xét làm dòng Ưng biến mất). Proposal mở lại P-08b là `VDR-NOTIFICATIONS@r2` (có từ [PR #390](https://github.com/loveoverflowcom/vink/pull/390)). | Signoff `VDR-NOTIFICATIONS@r2` thuộc chủ sản phẩm. |

**Cần chủ sản phẩm chốt:** 01_DESIGN_SPEC r2 (D7) vẽ trích đoạn của chính nhận xét được Ưng trong
dòng Ưng, còn `VDR-NOTIFICATIONS@r2` N4 và `#365` AC-01 chỉ cho trích đoạn ở nhận xét gốc/phản hồi
được duyệt. Runtime theo nguồn nghiệp vụ (không trả `excerpt` cho Ưng). Nếu chủ sản phẩm muốn có
trích đoạn, cần một revision VDR mới; phía Gateway chỉ cần trả `excerpt` cho `GroupKind::Ung` từ
facts đã đọc.

Lệnh đã chạy (PostgreSQL 17.11 container tạm, scope `systemd-run` `MemoryMax=11G`,
`CARGO_BUILD_JOBS=6`): `cargo test -p vink-notifications --lib` (27) và `--test postgres` (30, 2 bỏ
qua; lượt đầu FAIL vì CHECK `event_type` của `ingestion_receipts`/`notification_groups` chưa có
loại mới, migration `20261202000000` đã nới cả hai), `cargo test -p vink-app --lib notification`
(36), `cargo test -p vink-app --test postgres -- notification canonical_document first_publication`
(36), `cargo clippy -p vink-notifications -p vink-app -p xtask --all-targets -- -D warnings`,
`RUST_TEST_THREADS=4 cargo xtask verify postgres` PASS 41/41 (App 292, Identity 55, Notifications 30).
`verify discussion` không chạy: lõi `domain::endorsement` không đổi.

## 10. Nền tảng thiết kế R4 (#485)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | [VDR-NOTIFICATIONS-DESIGN@r1](../../decisions/proposals/notifications/VDR-NOTIFICATIONS-DESIGN.r1.toml) `PENDING`. Badge đỏ và chuông dưới Bàn viết chờ signoff cho đúng revision. |
| Thiết kế | [LayoutSpec R4](design.md) `DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`. Preview dùng hướng Final. |
| Triển khai | `web` ở mức primitive và specimen. Badge, dấu và chuông trong `vink-ui`; nhóm/dòng trong `vink-patterns`. Dùng fixture Ví dụ 2–4 và mẫu Ưng. Tích hợp shell, route, popover và polling ở §11–12. |
| Bằng chứng | Chạy generator `cargo xtask ui-tokens`. Build, test, ảnh và số đo ma trận specimen `NOT_RUN` theo yêu cầu của chủ sản phẩm cho lượt này. |

## 11. Web R4 (#486)

[LayoutSpec R4](design.md) và [bộ thiết kế](https://drive.google.com/drive/folders/1gLJYaMmg35WYpKJ0iXGp-p8JPpUs1Qhn)
mô tả giao diện. [VDR-NOTIFICATIONS-DESIGN@r1](../../decisions/proposals/notifications/VDR-NOTIFICATIONS-DESIGN.r1.toml)
giữ `PENDING`. Mức triển khai của lát này là `web`. Mốc thị giác giữ
`NO_APPROVED_REFERENCE`.

- **Shell → hộp thư.** `AdaptiveShell` dùng chung `OverlayLayer` và giữ nguyên main khi đổi
  kích thước. `Notifications` dùng scope credential từ `SessionOwner` và một owner danh sách
  cho popover và `/notifications`. Scope đổi dọn dữ liệu và bỏ phản hồi đang bay. Khách/SSR nhận
  shell và skeleton chung. Không lưu nội dung riêng vào Web Storage, IndexedDB hay HTTP cache.
- **Hộp thư → Gateway.** Một timer đếm khi tab hiện và có mạng. Trang đầu gửi Seen tới snapshot
  đã nhận. Read sử dụng nhóm/phiên bản đã hiển thị và không đợi đích. Đọc tất cả giữ snapshot và
  khóa lệnh qua retry, sau ACK đọc lại các trang đã mở để cập nhật trạng thái do Gateway xác nhận.
  Tín hiệu sau snapshot cập nhật badge; lần mở kế tiếp đọc đầu danh sách mới. Tải thêm dùng đúng cursor và giữ các trang trước khi lỗi.
- **Đích.** Reader tìm nhận xét chính xác bằng projection hiện hành cùng owner Discussion
  (kể cả khi đích nằm ở trang sau). Thấm giữ đích revision, Reader báo khi revision công khai đã đổi.
  Trang quyết định tác phẩm dùng route và dữ liệu riêng của Bàn viết (#477), giữ thao tác phản đối
  hiện có. Màn quyết định nhận xét lấy chi tiết riêng từ Gateway. Danh sách người Thấm đọc endpoint
  công khai theo revision và dọn các trang cũ khi mất quyền hoặc đổi phiên/revision.

## 12. Đích Thông báo trên mobile (#608)

`AdaptiveShell` ánh xạ `/notifications` và chèn `NavItem` giữa Bàn viết và Tài khoản khi
`SessionOwner` cấp `notification_scope`. Đích, badge và rail cùng đọc từ owner `Notifications`.
`BottomNavigation` sở hữu các ô bằng nhau và chiều cao tính cả safe area. Header các trang
dùng bố cục riêng của trang. Link native giữ lịch sử và chọn đúng đích ở `/notifications`.
Guest Inbox kế thừa shared NotFound và CTA la bàn Explore của #603.

Thử `verify web --scenario notifications` cho shell, badge và fence trình duyệt bằng
CDP. `verify web --scenario password` kiểm scope thật qua Identity và App Gateway với PostgreSQL scratch.
[#581](https://github.com/loveoverflowcom/vink/pull/581) là bằng chứng lịch sử về Chrome qua Identity,
App Gateway, socket Notifications và PostgreSQL scratch. Count đi 0 → 1 → 0 sau Seen,
dòng vẫn chưa Read. Ảnh c142 chỉ dùng phiên tổng hợp; c324 dùng cả dữ liệu Notifications mô phỏng.
Cả hai ở 320 × 800 CSS px, chữ 200%, Dark và source 91191186c1ac5ec6f4032dc0292af025eb2c0458.
[Ảnh Tài khoản c142](https://drive.google.com/file/d/1Tn18YgVIaAsWxt6hnCNHHyd77MZznXZN/view) ·
[Ảnh Hộp thư c324](https://drive.google.com/file/d/1Qzp95q0kUVlFwZxJdb1CNiiSpt6yst6D/view).

## 13. Công tắc Web Push và Service Worker (#940)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Theo [Product r2 và Contract r3](web-push.md#phạm-vi-và-quyền-duyệt). Web Push chưa bật production. |
| Thiết kế | [LayoutSpec §10](design.md#10-công-tắc-web-push-trên-thiết-bị-940) `DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`. |
| Triển khai | `web`: [model](../../../apps/vink-web/src/notifications/device.rs), [bridge web-sys](../../../apps/vink-web/src/notifications/device_browser.rs) và [Service Worker](../../../apps/vink-web/service-worker/vink-service-worker.js) tại `/vink-service-worker.js`, scope `/`. |
| Bằng chứng | Unit model và SW, E2E `verify web --scenario notifications` dùng fixture Gateway và `PushSubscription` giả lập. [Đo bundle/boot](../../engineering/web-performance-baseline.md) và [rollout, rollback, qualification](../../../infra/production/web-push.md) thuộc #941. |

## 14. Phát hành và phục hồi Web Push (#941)

Packager standalone ghim byte của Service Worker vào inventory active và Worker edge phục vụ URL
gốc trên Product origin. App có admission theo principal canary và socket xác minh quyền gửi.
Notifications đọc cấu hình từ mount riêng và yêu cầu tuyến provider đã qualification. Runtime
mặc định tắt và danh sách tuyến đủ điều kiện đang rỗng. [Runbook và ma trận thiết bị](../../../infra/production/web-push.md)

