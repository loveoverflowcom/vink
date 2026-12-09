# Notification Service — hợp đồng socket riêng tư v1 (draft, `#347`)

Hợp đồng giữa App (relay trong `vink-worker`, Gateway trong `vink-app`) và `vink-notifications`.
Ngữ nghĩa envelope, digest, receipt và ACK có fence do
[contract HTTP v1 của App §1](../../../../vink-app/contracts/http/v1/notifications.md#1-ngữ-nghĩa-liên-dịch-vụ-346-apprelay--347-notification-service)
sở hữu; tài liệu này chỉ định khung truyền, route, lỗi và các hạn service công bố. Mức kiến trúc:
`DESIGN_PROPOSED` (lựa chọn kỹ thuật của `#347`, không làm `VDR-NOTIFICATIONS-CONTRACT@r1` thành
`ACCEPTED`).

## 1. Truyền tải (`T-07 / CHOICE-21 = A` & Protobuf dual-codec `#887`)

- HTTP/1.1 trên Unix socket (hỗ trợ song song `application/protobuf` và `application/json`); không có TCP. Hai socket: **ingest** (relay) và **inbox** (Gateway).
- Schema `.proto` do dịch vụ sở hữu tại [common.proto](proto/vink/notifications/common/v1/common.proto), [ingest.proto](proto/vink/notifications/ingest/v1/ingest.proto) và [inbox.proto](proto/vink/notifications/inbox/v1/inbox.proto); golden fixture JSON + `.pb` nằm trong [fixtures](fixtures/).
- Thương lượng `Accept` / `Content-Type`: thiếu `Accept` hoặc `Content-Type` mặc định `application/json`; đòi `Accept` lạ trả `406 not_acceptable`, `Content-Type` lạ hoặc lặp trả `415 unsupported_media_type`.
- Phía consumer (`vink-app` / `vink-worker`): mặc định gửi Protobuf (`VINK_NOTIFICATIONS_RPC_CODEC=protobuf`, rollback về `json` bằng biến môi trường), chỉ nhận biên định danh scoped (`app-relay` chỉ thấy `common+ingest`, `app-inbox` chỉ thấy `common+inbox`), và luôn giữ nguyên chuỗi JSON `envelope` chuẩn hóa khi ingest để đối soát lại theo `payload_digest` SHA-256 gốc.
- Service chỉ trả lời kết nối có OS peer user bằng caller cấu hình cho socket đó; sai hoặc thiếu
  caller → `401 caller_unauthenticated` trước khi đọc body. Route của socket kia → `404 unknown_route`.
- Client kiểm UID tiến trình phục vụ socket trước khi gửi; sai UID thì không gửi gì.
- Deadline mỗi lời gọi ở service: 5 s (relay bao lời gọi trong `send_timeout` 10 s, ngắn hơn lease
  30 s). Body tối đa 1 MiB. Mọi phản hồi có `Cache-Control: no-store`.
- Lỗi luôn có dạng `{"error":{"code":"…","message":"…"}}` (hoặc `ErrorEnvelope` Protobuf tương đương), message cố định, không lặp lại input.

## 2. Ingest (socket ingest)

`POST /v1/ingest`

```json
{"events": [{"event_id": "019a9b10-0001-7000-8000-000000000101", "envelope": "<envelope wire, nguyên byte>"}]}
```

- Tối đa 100 sự kiện (`413 batch_too_large`). `envelope` là chuỗi JSON đã chuẩn hóa kèm
  `payload_digest`, đúng như App lưu và gửi; service parse từ chính chuỗi đó (từ chối khóa lặp,
  field lạ, UUID không chuẩn, recipient chưa sắp hoặc trùng).
- Mỗi sự kiện chạy trong transaction riêng, theo thứ tự. Phản hồi `200` có đúng một kết quả cho
  mỗi sự kiện, cùng thứ tự:

```json
{"results": [{"event_id": "019a9b10-0001-7000-8000-000000000101", "status": "applied"}]}
```

| `status` | Khi nào | Relay làm gì (`#346`) |
| --- | --- | --- |
| `applied` | Receipt mới và hiệu ứng (tín hiệu, đối soát, hoặc không gì với sự kiện cũ/muộn/invalidation không lưu) đã commit cùng nhau | ACK có fence |
| `already_applied` | Đã có receipt cùng `event_id` và cùng digest | ACK có fence |
| `payload_mismatch` | Đã có receipt cùng `event_id`, digest khác; không ghi gì | Dead letter chờ vận hành |
| `rejected_invalid` | Digest sai, schema/type/shape sai, `event_id` khác với envelope, `admin.notice.reserved` | Dead letter |
| `transient_unavailable` | Lỗi database; transaction đã rollback | Retry có backoff |

Body batch sai khung → `400 invalid_request` (không có kết quả nào; relay retry cả lô).

## 3. Inbox (socket inbox)

`{recipient}` là UUID chữ thường mà Gateway đã giải từ phiên. Service không thể tự kiểm phiên; chỉ
Gateway đã xác thực được chọn `recipient` (`K5`).

| Route | Body | Phản hồi `200` |
| --- | --- | --- |
| `GET /v1/inboxes/{recipient}/count` | — | `{"status":"fresh","unseen_group_count":n,"as_of_snapshot":"s42","max_staleness_seconds":60}` |
| `GET /v1/inboxes/{recipient}/groups?limit=1..50&cursor=…` | — | `{"inbox_snapshot":"s42","seen_snapshot":"s40","groups":[…],"next_cursor":"c41.<uuid>"\|null}` |
| `POST /v1/inboxes/{recipient}/seen` | `{"command_key","up_to_snapshot"}` | `{"seen_snapshot":"s42"}` |
| `POST /v1/inboxes/{recipient}/read` | `{"command_key","group_id","observed_group_version"}` | `{"group_id","group_version","unread"}` |
| `POST /v1/inboxes/{recipient}/mark-all-read` | `{"command_key","up_to_snapshot"}` | `{"up_to_snapshot","groups_marked"}` |

Mỗi nhóm trong `groups`: `group_id`, `event_type`, `target` (đúng object `target` của envelope mới
nhất, §2.4 của contract App), `group_version`, `signal_version`, `unread`, `unseen`, `actor_count`,
`item_count`, `actors_preview` (≤ 3 `PrincipalId`, mới nhất trước), `action_required`,
`publication_epoch` (mốc COM-11 để Gateway so với epoch hiện hành), `created_at`, `last_signal_at`,
`expires_at`. Nhóm hết hạn hoặc về 0 không bao giờ được trả.

Từ `#348`, nhóm `comment.root.approved`/`comment.reply.approved` có thêm `contributions`:
`{"newest": [{"comment_id","actor_id"}…], "total": n}`, tối đa 16 đóng góp còn hiệu lực, mới
nhất trước, đọc trong cùng snapshot của trang. Gateway dùng nó để chọn bình luận hợp lệ mới nhất
khi bình luận mới nhất mất quyền trước lúc invalidation tới, và tính lại preview/số người. Loại
khác trả `contributions: null`. Service vẫn không lưu thân bình luận (Thin Pointer).

Từ `#365`, nhóm `comment.endorsement.ung.changed` (Ưng nhận xét) có `target` kiểu
`work_comment_endorsement` và đếm actor như Thấm: một nhóm cho mỗi `(người nhận, comment_id)`,
`P-02B` theo actor + nhận xét (bảng `ung_marks`), `P-03A` khi bỏ Ưng; `contributions: null`.
Invalidation bình luận không đụng nhóm Ưng: Gateway lọc theo quyền hiện hành của nhận xét.

- **Snapshot/version (`T-05`)**: token `s<n>` là giá trị dãy số của hộp thư. Mọi thay đổi của một hộp
  thư lấy số kế tiếp khi giữ khóa dòng hộp thư, nên thứ tự số là thứ tự commit. Token lớn hơn số đã
  commit → `422 invalid_snapshot`.
- **Seen**: `seen = max(seen, up_to)`; ACK cũ là no-op thành công; không đổi `unread`.
- **Read**: đánh dấu đã đọc mọi tín hiệu tới `observed_group_version`; tín hiệu mới hơn vẫn chưa đọc,
  thay đổi âm thầm (preview, membership) không giữ nhóm chưa đọc. Phiên bản chưa từng có →
  `422 invalid_group_version`; nhóm không thuộc hộp thư hoặc đã hết hạn → `404 not_found`.
- **MarkAllRead**: chỉ các nhóm đã có tại snapshot, chỉ tín hiệu tới snapshot.
- **Idempotency**: cùng `recipient` + `command_key` (1–128 ký tự ASCII in được) + cùng lệnh/tham số
  trả lại đúng câu trả lời đã lưu trong 7 ngày; khác lệnh/tham số → `422 idempotency_key_reused`.
- Lỗi database → `503 dependency_unavailable`; không bao giờ trả `0` hay danh sách rỗng thay lỗi
  (`P-04B`). Hạn trễ của badge mà Gateway được phép phục vụ: `max_staleness_seconds = 60`.
- **Cổng recovery:** khi vận hành đang đối soát sau restore (`maintenance recovery begin`), mọi route
  inbox trả `503 recovering`; Gateway coi như nguồn không khả dụng (`stale` nếu còn mốc trong hạn,
  không thì `503`), không bao giờ thành `0`. Ingest không bị chặn. `/health/ready` báo
  `checks.recovery = "serving" | "recovering" | "unknown"` nhưng không vì thế mà not ready.

## Fixture cho provider và caller

[Fixture RPC](fixtures/) bao gồm request cho Ingest và ba lệnh Inbox, response của sáu thao tác và các lỗi mẫu. Provider đối chiếu response qua router thật với PostgreSQL scratch. Gateway và relay kiểm cùng fixture bằng bộ xử lý wire của mình. Ba lệnh Inbox nhận path recipient do Gateway xác thực.

## 4. Hạn công bố

| Hạn | Giá trị | Ý nghĩa |
| --- | --- | --- |
| Tuổi nhóm (`P-06A`) | 180 ngày từ lúc tạo | Không gia hạn; nhóm do replay tạo được tính tuổi từ `occurred_at` của sự kiện gốc |
| `late_event_cutoff` (`P-13B`) | 30 ngày | Sự kiện xảy ra lâu hơn: có receipt, đối soát dấu/membership, không tạo hay hồi sinh nhóm |
| Receipt và fence bình luận | 45 ngày | Dài hơn replay horizon 30 ngày của App và `late_event_cutoff` |
| Dấu Thấm và dấu Ưng (`P-02B`, `#365`) | 400 ngày từ lần đổi cuối | Phòng thủ thêm cho thứ tự/replay; bảo đảm suốt đời đến từ fact `first_selection` của App |
| Câu trả lời lệnh ACK | 7 ngày | Cửa sổ idempotency của `command_key` |
| `max_staleness_seconds` (`P-04B`) | 60 | Hạn trễ count Gateway được phục vụ |
| Recovery horizon | 30 ngày | Bằng replay horizon của App; runbook và RPO theo loại sự cố ở [§7.3](../../../../../docs/domains/notifications/implementation.md#73-retention-sự-kiện-muộn-và-phục-hồi) |

## Web Push V1

Ingest giữ `work.moderation.decided` v1 cho quyết định tác phẩm thường và cả hai kết luận #732.
Từ đích `work_moderation_decision`, dùng version kết quả đã commit bằng `source_order`. Một khóa
nghĩa vụ push theo environment, recipient, work, revision và decision version được claim cùng
giao dịch ghi intent. Hai tín hiệu cùng định danh chỉ có một intent dù khác nhóm hoặc thứ tự.
Bản ghi độc lập còn đủ điều kiện vẫn có intent. Ingest bỏ sự kiện tiếp nhận, replay hoặc tự đóng
khi xét push. Kết luận dùng chung hợp đồng ingest hiện có.
[Fixture intent](fixtures/web-push.decision-intents.json) · [SSOT](../../../../../docs/domains/notifications/web-push.md#allowlist-v1).

Đặc tả #937 · [Authority và recovery](../../../../../docs/domains/notifications/web-push.md) ·
[Fixtures](fixtures/web-push.contract.json). Cả bốn route dành cho inbox socket của Gateway ở lát runtime #938. Mặc định khả năng đăng ký tắt. Schema `inbox.proto`; `application/protobuf`,
`Cache-Control: no-store`, body tối đa 4 KiB. Xác thực Unix peer trước khi đọc body.

| Đường dẫn dưới `/v1/inboxes/{recipient}/push/` | Request → Response |
| --- | --- |
| `POST config` | `WebPushConfigRequest` → `WebPushConfig` |
| `POST register` | `WebPushRegisterRequest` → `WebPushBinding` |
| `PUT update` | `WebPushUpdateRequest` → `WebPushBinding` |
| `POST revoke` | `WebPushRevokeRequest` → `WebPushBinding` |

Gateway giải recipient từ Product principal và gửi môi trường, installation ref và session fence ref
đã xác thực. Session fence ref mờ, chỉ dùng tra trạng thái authority và không dùng để đăng nhập.
Notifications xét scope trước khi đọc hoặc ghi. Config trả installation revision làm fence CAS
cho command; update/revoke còn phải kèm binding generation. Exact retry kiểm epoch và authority
hiện tại, đồng thời kiểm generation đã commit vẫn là kết quả mới nhất trước khi trả receipt.
Gateway giữ quan hệ giữa token scope Product và revision của RPC.

`POST /v1/push/deny-session` nhận tham chiếu Product không dùng đăng nhập từ peer App
trên inbox socket. Nó ghi deny fence của phiên và thu hồi các binding liên quan trong cùng
giao dịch. Worker kiểm lại phiên qua App và Identity ngay trước gửi.

Dùng common RPC `ErrorEnvelope`. Code cho version, scope, generation, quota, subscription,
payload và idempotency theo [Product contract](../../../../vink-app/contracts/http/v1/notifications.md#web-push-v1).
Sai peer hoặc fence không dùng được trả `401 caller_unauthenticated`; sai socket/route trả
`404 unknown_route`; cổng recovery đóng trả `503 recovering` cho lệnh ghi. Config có thể báo
`RECOVERING` mà không cấp key/grant. Code lạ được coi là refusal chung.

### Cửa sổ nhận đăng ký và key đã ghim

Config chỉ trả key đang nhận đăng ký. Lệnh tạo hoặc thay subscription đối chiếu installation
revision, generation, authority và key nhận đăng ký ở thời điểm commit. Key cũ chỉ còn quyền
ký cho binding hợp lệ đã ghim, không dùng làm dự phòng. Hạn admission và cấu hình nguồn không
được quay lùi khi phục hồi DB Notifications. Khi chưa có key kế tiếp, chặn đăng ký mới và thay
subscription của môi trường đó, giữ quyền gửi đã cấp cho binding khác. Lỗi đã quy được cho
endpoint chỉ ảnh hưởng đúng binding generation. Không mở route riêng và không đổi Protobuf.
[Fixture key lifecycle](fixtures/web-push.key-lifecycle.json) · [Điều kiện đủ tư cách của provider](../../../../../docs/domains/notifications/web-push.md#giới-hạn-giữ-tag-endpoint-và-cửa-sổ-khóa).
