# Notifications v1 & Danh sách Thấm công khai — Hợp đồng đề xuất (ngoài Web)

**Trạng thái:** Hợp đồng đề xuất r1. §1 phía App/Relay (`#346`) đã triển khai: envelope chuẩn hóa
(`domain::notification`, hai digest ví dụ ở §3 được kiểm từng byte), outbox và relay ACK có fence
([registry §6](../../../../../docs/domains/notifications/implementation.md#6-hiện-trạng-346-producer-outbox-và-relay-phía-app)).
Notification Service (`#347`, phần đầu) đã có socket v1. Route Gateway của `#348` đã triển khai ở
mức `persistence-api` (§2.8, [registry §8](../../../../../docs/domains/notifications/implementation.md#8-hiện-trạng-348-gateway-inbox-quyết-định-riêng-và-danh-sách-thấm)):
count, inbox, `Seen`/`Read`/`MarkAllRead`, chi tiết quyết định riêng, danh sách Thấm công khai và
trích đoạn bình luận (`#365`). Ví dụ §3 đã được đối chiếu với runtime; số liệu trong ví dụ chỉ minh họa.
Tài liệu này đặc tả hợp đồng giao sự kiện từ App/Relay (`#346`) tới Notification Service
(`#347`) và hợp đồng App Gateway (`#348`) cung cấp cho Web và CMP/mobile theo `P-14A`.
Gateway dùng dịch vụ nội bộ của `#347` để đọc nhóm và ghi ACK.

- **Yêu cầu sản phẩm:** [PRD §16](../../../../../docs/product/requirements.md#16-thông-báo-cộng-đồng-và-danh-sách-thấm-công-khai-notifications-v1) (`NOTIF-01..10`)
- **Đặc tả miền, Event Inventory & UX bằng chữ:** [docs/domains/notifications/architecture.md](../../../../../docs/domains/notifications/architecture.md)
- **Bảng truy vết & điều kiện bàn giao:** [docs/domains/notifications/implementation.md](../../../../../docs/domains/notifications/implementation.md)

> Mọi JSON minh họa dưới đây là **ví dụ hợp đồng độc lập Leptos/DOM/HTML** dùng chung giữa
> `#346`–`#348` và làm đầu vào dựng fixture/client; không phải fixture đang chạy trên `develop`.

---

## 1. Ngữ nghĩa liên dịch vụ (`#346` App/Relay ↔ `#347` Notification Service)

### 1.1. Event Envelope & Chính sách tối thiểu dữ liệu

Theo N6 của `VDR-BOT-ACCOUNT@r3` (#1285), App giữ lại người nhận là thành viên trước khi tạo envelope.
Nếu lọc hết người nhận, App bỏ thông báo đó. Sự kiện vô hiệu hóa vốn không có người nhận vẫn được
ghi. Thay đổi chỉ áp dụng cho sự kiện mới, không sửa dữ liệu relay đã lưu.

App xác định `event_type`, `recipient(s)`, quyền lúc phát và thứ tự nguồn **bên trong giao dịch
nghiệp vụ PostgreSQL đã khóa**. Relay không đọc thêm trạng thái nghiệp vụ để tự đoán người nhận;
Notification Service không đọc trực tiếp App DB hay Identity DB (`K4`).

| Trường envelope | Kiểu & Ngữ nghĩa bắt buộc | Quy tắc bất biến |
| --- | --- | --- |
| `event_id` | UUID duy nhất của lần phát nguồn | Khóa chống trùng chính ở `ingestion_receipt`. Cùng `event_id` + cùng nội dung chỉ có một hiệu ứng. |
| `event_type` | Enum đóng (`comment.root.approved`, `comment.reply.approved`, `work.moderation.decided`, `comment.moderation.adverse`, `work.endorsement.tham.changed`, `comment.endorsement.ung.changed`, `admin.notice.reserved`, `notification.invalidation`) | Phạm vi runtime v1 gồm 5 nhóm nghiệp vụ của R3, Ưng nhận xét (`#365`, `VDR-NOTIFICATIONS@r2`) và invalidation. `admin.notice.reserved` chỉ dành trước (`P-05`, `TYPE_ONLY_NOW`); **Follow** nằm ngoài phạm vi. |
| `schema_version` | Số nguyên dương (`1`) | Cho phép nâng cấp schema an toàn mà không làm hỏng delivery cũ đang đợi retry. |
| `source_owner` | `"discussion"` \| `"publication_moderation"` \| `"endorsement"` \| `"principal"` | Phục vụ truy vết và tách luồng nếu `#346` chọn `T-01 B`. |
| `activation_epoch` | Mốc/epoch kích hoạt tính năng gắn tại commit nguồn | Ghi theo **thời điểm commit giao dịch nguồn**, không lấy giờ Relay. Sự kiện có mốc trước activation bị bỏ qua; không backfill lịch sử. |
| `source_order` | Phiên bản tăng đơn điệu trong phạm vi đối tượng tại nguồn: `moderation_version` theo bình luận, `decision_version` theo revision, `accepted_order` theo (actor, tác phẩm, revision), hoặc version vòng đời của đối tượng bị vô hiệu hóa. | Bên nhận so sánh trong cùng phạm vi để đối soát delivery đến đảo thứ tự. |
| `publication_stamp` | `{epoch, readable}` chụp từ Publication trong giao dịch nguồn đối với tương tác root/reply/Thấm. | Mốc COM-11 độc lập với `activation_epoch` và `source_order`. Chỉ tạo tín hiệu tương tác đủ điều kiện trong epoch công khai đó. `remove` vẫn đối soát âm thầm khi tác phẩm đã ẩn hoặc đổi revision. |
| `occurred_at` | RFC 3339 UTC, ghi bền cùng sự kiện tại App | Mốc hiển thị/tính hạn trễ. Thứ tự nghiệp vụ lấy từ version nguồn. |
| `actor_id` | `PrincipalId` (UUID) hoặc `null` với quyết định hệ thống/kiểm duyệt | Không gửi tên hiển thị, email hay tên moderator; Gateway hydrate tên/avatar công khai tại lúc đọc. |
| `recipients` | Mảng không rỗng `PrincipalId` đã loại self và dedup tại nguồn (trừ invalidation toàn cục theo target) | Tối đa đã rút gọn theo `P-01B` (`reply` gửi tối đa `{direct_target_author, root_author} \ {actor}`). |
| `target` | Với sự kiện nghiệp vụ, dùng các ID và version của kiểu đích ở §2.4. Với `notification.invalidation`, dùng kiểu nội bộ `work` + `work_id`, `comment` + `work_id, comment_id` hoặc `principal` + `principal_id`. | Loại đối tượng chỉ phạm vi cần đối soát. Gateway vẫn kiểm quyền hiện hành tại list/open. Invalidation và `admin.notice.reserved` không tạo dòng inbox. |
| `semantic_kind` | Chỉ dấu ngữ nghĩa cho gom nhóm & quyết định (`approved` \| `rejected` \| `removed` \| `add` \| `remove` \| `invalidate`) | Với Thấm: chỉ phát khi `EndorsementDelta` là `Add` hoặc `Remove`; không phát `EndorsementDelta::None`. Với tác phẩm: phân biệt `approved` với `rejected` (`P-07A`, `P-11b`). |
| `first_selection` | Boolean bắt buộc đối với Thấm `add`, lấy từ lịch sử actor/target đã khóa ở Endorsement. Với các sự kiện khác, bỏ trường này. | Chỉ lượt chọn đầu tiên đủ điều kiện tạo tín hiệu. Mỗi lần chọn lại vẫn mang thứ tự nguồn để đối soát membership (§1.2). |
| `action_required` | `bool` | Chỉ `true` khi chủ nội dung thực sự cần hành động (`P-11a`); `NeedsAdmin` / retry exhausted không phát event cho tác giả. |
| `payload_digest` | SHA-256 dạng hex chữ thường, tính trên envelope chuẩn hóa bên dưới. | Hai bên tính độc lập để phát hiện cùng `event_id` nhưng khác nội dung. |

Trong ví dụ wire v1, bỏ duy nhất trường `payload_digest`. Ghi các khóa ở **mọi** cấp theo
thứ tự từ điển ASCII, mảng `recipients` theo thứ tự UUID chữ thường tăng dần, các mảng khác
giữ nguyên thứ tự. Mã hóa JSON UTF-8 đặc, không khoảng trắng hay newline ngoài chuỗi; số nguyên
dùng thập phân chính xác, chuỗi ASCII định danh/enum/thời điểm giữ nguyên giá trị. Từ chối khóa
lặp, field lạ hoặc recipient trùng. Bên nhận tính lại digest trước khi đọc receipt. Digest gửi
sai trả `rejected_invalid`; digest hợp lệ nhưng khác receipt trước cho cùng ID trả `payload_mismatch`.

Với tín hiệu tác giả nhận muộn sau lần ẩn rồi tái công khai, Gateway đối chiếu
`publication_stamp` tại nguồn với trạng thái đọc và epoch hiện hành theo COM-11. Tên tác phẩm,
revision hay `moderation_version` trùng nhau giữa hai lần công khai vẫn phải qua phép đối chiếu
này. Chi tiết quyết định riêng theo N3 dùng quyền của người viết.

**Cấm tuyệt đối trong envelope, receipt và log vận hành:** thân bài viết, thân bình luận, địa chỉ
email, mật khẩu/token phiên, danh tính cá nhân người kiểm duyệt và ghi chú kiểm duyệt nội bộ (`MOD-12`).

### 1.2. Activation Boundary, Cutoff & Late Delivery

- **Ghim activation tại commit nguồn (`T-01`):** Giao dịch App chỉ enqueue event khi giao dịch đó
  chạy dưới mốc activation đã bật (cấu hình/epoch commit). Event sinh trước activation hoặc trước
  cutoff phục hồi bị loại có chủ đích; **không backfill** từ dữ liệu lịch sử cũ trước khi bật
  Notifications.
- **Sự kiện đến muộn (`P-13B`, `T-08`):** Notification Service đặt ngưỡng tuổi tối đa cho sự kiện đến
  muộn so với chính sách 180 ngày (`N8`). Sự kiện đã trễ quá tuổi nhóm hoặc quá retention cutoff không
  được phép tạo hoặc hồi sinh một nhóm inbox hết hạn; tuy nhiên, đối với `work.endorsement.tham.changed`,
  dấu chống báo lại `P-02B` vẫn phải được đối soát đúng mà không làm hiện thông báo cũ.
- **Thấm lần đầu qua mốc activation (`P-02B`):** Với mỗi `add`, App phải cung cấp fact từ giao
  dịch Endorsement đủ để phân biệt lần chọn đầu trong vòng đời (actor, Thấm, work, revision) và
  lần chọn lại. Ví dụ: Add trước activation → Remove → Add sau activation chỉ đối soát membership.
  Tương tự, khi relike đến trước delivery đầu, hoặc bản restore thiếu receipt đầu tiên, bên nhận
  không được coi việc chưa thấy receipt là bằng chứng “lần đầu”. Dùng thứ tự nguồn của chính
  actor/target để giữ trạng thái mới nhất khi replay. Chỉ Add đầu đủ điều kiện mới có thể tạo
  tín hiệu một lần; Add cũ đến sau không đảo ngược Remove hay đánh thức nhóm đã đóng.
  `#346` và `#347` cùng chốt cách lấy fact, dấu tối thiểu và horizon phục hồi theo `T-01/04/08`.

### 1.3. Delivery Receipt, Payload Mismatch & Fenced ACK (`#346` ↔ `#347`)

Giao tiếp qua hai database không dùng transaction phân tán; chu kỳ giao tuân chặt:

1. **Claim ngắn (`#346`):** Relay khóa bản ghi delivery ở App DB, tăng `claim_generation`, gán lease
   hữu hạn và `COMMIT` trước khi mở I/O mạng.
2. **Giao ngoài transaction App:** Relay gửi batch/event qua kênh xác thực nội bộ (`T-07`) tới
   Notification Service kèm `event_id` và `payload_digest`.
3. **Receipt + Effect nguyên tử tại Notification DB (`#347`):** Notification Service chạy một
   transaction cục bộ kiểm tra `ingestion_receipt(event_id)`:
   - Chưa có `event_id` và sự kiện hợp lệ, còn trong phạm vi activation/cutoff: ghi `ingestion_receipt(event_id, payload_digest, …)` + áp dụng hiệu ứng
     rollup/invalidation (`group_key`, `actor_count`, `actors_preview`, `P-02B` suppression,
     `signal_version`) trong **cùng transaction**, trả `status = "applied"`.
   - Đã có `event_id` và **khớp** `payload_digest`: không áp dụng hiệu ứng lần hai, trả
     `status = "already_applied"`.
   - Đã có `event_id` nhưng **lệch** `payload_digest`: từ chối ghi, không coi là replay hợp lệ, trả
     `status = "payload_mismatch"` để Relay đưa vào trạng thái lỗi cần đối soát/cảnh báo (dead-letter /
     quarantine).
   - Sự kiện tới muộn ngoài cutoff: ghi nhận đã xử lý và trả `applied` mà không tạo tín hiệu inbox; đối soát dấu `P-02B` theo §1.2. Type quản trị chỉ dành trước và envelope sai schema/digest trả `status = "rejected_invalid"`.
   - Quá tải/DB tạm lỗi: trả `status = "transient_unavailable"` để Relay backoff/retry có giới hạn.
4. **Fenced ACK (`#346`):** Nhận được `applied` hoặc `already_applied`, Relay khóa bản ghi delivery tại
   App DB và chỉ đánh dấu hoàn tất khi `claim_generation` vẫn khớp lease đang giữ. Nếu mất ACK hoặc
   lease hết hạn trước đó, lần retry của worker mới gửi lại cùng `(event_id, payload_digest)` sẽ
   nhận `already_applied` an toàn.
5. **Restore lệch mốc (`T-08`, Epic AC-15):** Nếu Notification DB phải restore về thời điểm cũ hơn mốc
   App đã ACK trong giới hạn recovery horizon công bố, kênh vận hành/replay của `#346` + `#347` cho
   phép phát lại các sự kiện trong cửa sổ phục hồi (kể cả đã ACK ở App) nhưng **không** hồi sinh các
   nhóm đã vượt quá trần 180 ngày (`P-13B`). Ở chiều ngược lại (App lùi mốc, Notification còn các
   hiệu ứng từ thời điểm muộn hơn), đối soát phần projection bị ảnh hưởng với nghiệp vụ đã commit
   ở nguồn có thẩm quyền trước khi phục vụ lại. Trong lúc chưa xác minh, trả trạng thái không khả
   dụng cho phần đó. Hai owner diễn tập cả hai chiều trong recovery horizon/RPO đã công bố (`#347` AC-06).

---

## 2. Ngữ nghĩa Gateway (`#348`) ↔ Client (Web, CMP/mobile theo `P-14A`)

### 2.1. Hai ranh giới xác thực & Bộ nhớ đệm tách biệt

Client (Web, CMP/mobile hoặc HTTP client thử nghiệm) **chỉ giao tiếp với App Gateway**; không có
endpoint nào nối trực tiếp tới Notification Service (`K5`).

| Bề mặt đọc/ghi | Chủ sở hữu dữ liệu | Yêu cầu phiên / Quyền | Chính sách `Cache-Control` |
| --- | --- | --- | --- |
| Badge count, trang Inbox, ACK `Seen`, `Read`, `MarkAllRead`, Chi tiết quyết định riêng | Notification Service (dữ liệu nhóm/con trỏ) + App Gateway (authz/hydration) | Bắt buộc phiên thật (`__Host-vink_session` hoặc `Authorization: Bearer`). Server tự giải `PrincipalId`. Khách nhận `401`. Mọi lệnh ghi qua Gateway, kể cả bằng Bearer, đòi `Origin` bằng `VINK_PUBLIC_ORIGIN` và kiểm standing khi ghi. | `Cache-Control: no-store` (mọi phản hồi 2xx và lỗi). Không `ETag`, không dùng chung cache giữa các phiên. |
| Danh sách người Thấm công khai (`WorkId + RevisionId`) | App / Endorsement (`work_endorsements` + phép chiếu hồ sơ công khai) | Actor-free (không bắt đăng nhập); khách vẫn xem được khi tác phẩm có `publications` đúng `RevisionId` đó. Không có bản công khai hiện hành trả `404`. | `200`/`304`: `Cache-Control: private, no-cache` kèm strong `ETag` trên đúng byte phản hồi (kiểm lại visibility, membership và projection trước `If-None-Match`, giống `READ-01`). Mọi lỗi: `no-store`. |

**Scope Web (#486).** `GET /auth/session/account` và `account` trong `GET /auth/session` (#492)
có thể trả `notification_scope`, một dấu MAC tách mục đích theo principal và credential đã xác nhận. Web gửi `X-Vink-Notification-Scope` trên
mọi request riêng `/me/notifications…`. Header sai scope trả `401` trước khi đọc/ghi hộp thư, kể
cả cùng principal dùng cookie mới. Client dùng dấu này cùng generation trong bộ nhớ. Dấu scope
không xác lập quyền. Client v1 cũ không gửi header tiếp tục dùng xác thực và quy tắc token gốc.

### 2.2. `inbox_snapshot`, `group_version`, `signal_version` và ACK đơn điệu

Để bảo đảm các bất biến `N5`, `N6`, `P-09A`, `P-10A` qua nhiều tab, retry và mất ACK:

- **`inbox_snapshot`:** Chuỗi/token đại diện mốc nhất quán theo **thứ tự commit của Notification DB**
  (không dùng `now()`/`created_at`/UUID trước commit — `T-05`). Phản hồi `GET` trang đầu inbox trả về
  `inbox_snapshot` mới nhất đã quan sát. Chỉ chấp nhận token do server phát cho chính chủ
  hộp thư; không cho client tự chọn watermark tương lai. Một token đã cấp vẫn dùng được từ
  tab khác của cùng chủ theo quy tắc idempotency.
- **`group_version` vs `signal_version`:**
  - `group_version` tăng mỗi khi nhóm có thay đổi quan sát được (thêm actor, bỏ Thấm giảm count,
    cập nhật preview, đánh dấu Read).
  - `signal_version` chỉ tăng khi có **tín hiệu nghiệp vụ mới thật sự** cần báo trên badge (không tăng
    khi đối soát âm thầm relike `P-02B` hoặc khi bỏ actor làm giảm count `P-03A`).
- **Ba lệnh ACK đều idempotent (`P-09A`, `P-10A`):**
  1. `Seen(up_to_snapshot, command_key)`: Tiến watermark `seen_snapshot = max(seen_snapshot, up_to_snapshot)`
     cho đúng `PrincipalId` của phiên. Không làm thay đổi trạng thái `is_read` của bất kỳ nhóm nào.
     ACK cũ mang snapshot nhỏ hơn `seen_snapshot` hiện tại là no-op thành công và không xóa tín hiệu mới.
  2. `Read(group_id, observed_group_version, command_key)`: Đánh dấu `is_read = true` cho phiên bản
     nhóm mà người dùng đã thấy, **kể cả khi việc mở trang đích tiếp theo bị lỗi hoặc mất quyền**. Nếu
     tín hiệu mới đã nhập cùng nhóm sau phiên bản đã thấy, ACK ghi nhận phần đã thấy và giữ
     phần mới chưa đọc. Ví dụ tab A thấy G/v1, tab B làm G lên v2 với tín hiệu mới trước khi
     ACK v1 tới: lần đọc kế vẫn thấy cập nhật v2 là unread. Nếu v2 chỉ sửa membership/preview
     âm thầm, ACK v1 đọc hết tín hiệu đã thấy. Thực hiện theo mốc tín hiệu tương ứng với
     `observed_group_version` trong G; `T-05` sở hữu cách lưu. `Read` không tiến `Seen`.
  3. `MarkAllRead(up_to_snapshot, command_key)`: Chỉ đánh dấu đã đọc các nhóm unread của chủ phiên có
     tín hiệu thuộc snapshot đã xác nhận. Nhóm mới hoặc phần tín hiệu sau `up_to_snapshot` vẫn
     chưa đọc; một chỉnh sửa preview không sinh tín hiệu sẽ không cản việc xác nhận snapshot cũ.
     Cả ba lệnh kiểm chủ phiên, scope và version được cấp. Cùng chủ, `command_key` và cùng
     lệnh/tham số trả lại kết quả ACK khi retry; đổi lệnh/tham số với cùng khóa trả `422
     idempotency_key_reused`. ACK cũ hợp lệ tới trễ không phải lỗi xung đột.

### 2.3. Trạng thái Badge & Hạn hội tụ (`P-04B`)

Endpoint đếm nhẹ cho polling 30–60 giây trả về `freshness` rõ ràng để client không bao giờ nhầm lỗi
hoặc dữ liệu cũ với `0`:

- `status = "fresh"`: kèm `unseen_group_count` (số nguyên `>= 0`), `count_is_lower_bound`,
  `as_of_snapshot`, `max_staleness_seconds` (`60`).
- `status = "stale"`: Notification Service hoặc App DB không trả lời, nhưng Gateway còn count đã xác
  minh cho chính principal này trong `60` giây; kèm `last_known_count`, `count_is_lower_bound`,
  `as_of_snapshot`, `age_seconds`, `reason = "dependency_unavailable"`. Bộ nhớ count nằm trong tiến
  trình App, theo principal, tối đa 10 000 mục; khởi động lại thì mất (trả `503` cho tới lần xác minh kế).
- Lỗi dịch vụ / dependency mất kết nối và không có count còn hạn: HTTP `503 dependency_unavailable`
  (không trả `200` với `0`).
- **Count theo quyền (`#348`):** count thô của service chỉ là cận trên. Khi nó bằng `0` Gateway trả
  `0` ngay (một lời gọi). Khi lớn hơn `0`, Gateway đọc tối đa 2 lô × 50 nhóm mới nhất (mọi nhóm
  chưa Seen nằm đầu danh sách vì sắp theo tín hiệu mới nhất), áp đúng quy tắc §2.4 và chỉ đếm nhóm
  được phép hiện. Còn nhóm chưa Seen ngoài 100 nhóm đó thì `count_is_lower_bound = true` (client
  hiển thị dạng `99+`).

### 2.4. Typed Target & Chi tiết quyết định riêng (`P-12A`, `P-14A`)

Đích nghiệp vụ trong payload JSON là **dữ liệu có cấu trúc theo kiểu**, không ép Web route/HTML. Web
hoặc CMP tự ánh xạ sang route hoặc màn hình gốc của mình:

| `target.kind` | Trường định danh bắt buộc | Đích điều hướng nghiệp vụ (Web / CMP) |
| --- | --- | --- |
| `work_comment_thread` | `work_id`, `comment_id`, `moderation_version` | Mở tác phẩm tại bình luận gốc (nếu còn hợp lệ); nếu mất quyền, mở trạng thái ẩn/tombstone/không khả dụng. |
| `work_comment_reply` | `work_id`, `root_id`, `reply_context_kind` (`root` hoặc `reply`), `reply_target_id` (nullable), `comment_id`, `moderation_version` | Mở phản hồi `comment_id` dưới `root_id`. Nếu đích trực tiếp là root thì `reply_target_id = root_id`; nếu đích là reply đã purge thì giữ `reply_context_kind = "reply"` và trả `reply_target_id = null`. |
| `work_endorsement` | `work_id`, `revision_id` | Mở tác phẩm tại phần Thấm (hoặc chỉ dẫn tới revision nếu bài đã cập nhật revision mới). |
| `work_comment_endorsement` | `work_id`, `comment_id` | Ưng nhận xét (`#365`): mở tác phẩm tại nhận xét `comment_id`; mất quyền thì mở trạng thái ẩn/không khả dụng như `work_comment_thread`. |
| `work_moderation_decision` | `work_id`, `revision_id`, `decision_version` | Mở **màn chi tiết quyết định riêng** của chủ tác phẩm (`P-12A`) cho đúng `(work_id, revision_id, decision_version)`. |
| `comment_moderation_decision` | `work_id`, `comment_id`, `moderation_version` | Mở **màn chi tiết quyết định riêng** của người viết bình luận (`P-12A`) cho đúng `(comment_id, moderation_version)`. |
| `admin_notice_reserved` | `notice_id` | Dành trước (`P-05`, `TYPE_ONLY_NOW`); v1 không sinh item runtime. |

Với root/reply gom nhiều contribution, khi đích mới nhất bị gỡ, Gateway chọn contribution mới
nhất còn hợp lệ làm đích, tính lại preview và số actor phân biệt. Nếu một actor vẫn còn bình
luận khác trong nhóm thì vẫn tính người đó. Chỉ ẩn nhóm khi không còn contribution hợp lệ.
Với reply, nguồn phân biệt trả lời root và trả lời reply qua `replied_to_reply`; nếu reply
đích đã purge và nguồn mất ID, dùng nhóm riêng theo `comment_id` của phản hồi mới, vẫn
gửi chủ root đủ điều kiện. Nếu còn ID của đích trực tiếp thì dùng ID đó để gom; Gateway chỉ
hiện ngữ cảnh được phép. `href` của một actor liên kết lấy từ phép chiếu hồ sơ công khai.

**Quy tắc lọc khi đọc (`#348`, `N4`, `COM-11`).** Gateway đọc một snapshot App cho mỗi lô ứng viên:
- Root/reply/Thấm chỉ hiện khi tác phẩm đang đọc được công khai (`publications` có hàng) **và**
  `publication_epoch` của nhóm bằng `work_publications.public_epoch` hiện hành
  (`Publication::should_notify_author`). Sau ẩn rồi công khai lại, nhóm của epoch cũ bị ẩn.
- Root và Thấm chỉ thuộc chủ tác phẩm. Với root/reply, đóng góp hợp lệ là bình luận
  `review = approved`, chưa gỡ, cùng tác phẩm và đúng tác giả; đích là đóng góp hợp lệ mới nhất trong
  `contributions` của service; không còn đóng góp hợp lệ thì ẩn nhóm.
- `work_moderation_decision` chỉ hiện cho chủ tác phẩm, kèm tựa của đúng revision, không cần bài công
  khai. `comment_moderation_decision` chỉ hiện cho người viết bình luận khi có quyết định
  reject/remove đúng `moderation_version`; tựa tác phẩm chỉ có khi bài đang công khai.
- Loại lạ, target sai kiểu hoặc `admin.notice.reserved` không bao giờ hiện.

**Trích đoạn bình luận (`#365`, `DESIGN_PROPOSED`).** Dòng `comment.root.approved` và
`comment.reply.approved` có `excerpt: {"text", "truncated"}` hoặc `null`; loại khác không có trường
này. Gateway hydrate từ đúng đóng góp được chọn làm đích, chỉ khi bình luận đang công khai trên tác
phẩm đọc được; chuẩn hóa NFC, gộp mọi khoảng trắng/xuống dòng thành một dấu cách, cắt tối đa 140
extended grapheme cluster (không tách dấu thanh tiếng Việt hay chuỗi emoji ZWJ). `truncated = true`
khi đã cắt; client tự thêm dấu “…” và giới hạn số dòng theo LayoutSpec. Notification Service không
lưu thân bình luận. Xem thêm [fixture JSON độc lập Web](fixtures/notifications-gateway.json).

**Ưng nhận xét (`#365`, đã có runtime).** `comment.endorsement.ung.changed` do Endorsement phát
trong cùng transaction với lệnh Ưng được chấp nhận (`persistence::endorsement::set_endorsement`,
`EndorsementTarget::Comment`) khi delta là `Add`/`Remove`; người nhận là tác giả nhận xét (đọc từ
dòng nhận xét đã khóa), loại self; `source_owner = "endorsement"`, `source_order = accepted_order`,
`first_selection` chỉ ở `add` và chỉ `true` cho lần chọn đầu của hàng giữ lại (giống Thấm). Đích
`work_comment_endorsement {work_id, comment_id}`; service gom theo `(người nhận, loại,
comment_id)` (`target_key = ung/{comment_id}`), áp `P-02B` theo actor + nhận xét bằng bảng dấu
`ung_marks` và `P-03A` (bỏ Ưng giảm đóng góp nhóm chưa đọc, về 0 thì ẩn). Gateway chỉ hiện dòng
cho chính tác giả nhận xét, khi nhận xét đang công khai trên tác phẩm đọc được ở đúng epoch đã
đóng dấu; `summary.kind = "comment_ung_rollup"`; dòng Ưng **không** có `excerpt` (trích đoạn theo
`VDR-NOTIFICATIONS@r2` N4 chỉ cho nhận xét gốc/phản hồi được duyệt). Danh sách công khai tiếp tục
giữ phạm vi Thấm tác phẩm (`P-08a`); không có danh sách người Ưng.

**Quy tắc màn chi tiết quyết định riêng (`P-12A`):**
- Chỉ chủ tác phẩm đọc được `work_moderation_decision`; chỉ tác giả bình luận đọc được
  `comment_moderation_decision`. Mọi actor khác (kể cả chủ tác phẩm đối với bình luận của người khác)
  nhận `404` không phân biệt.
- Luôn trả `outcome`, `action_required`, mã/lý do được phép hiển thị (`reason`), `decided_at`, và
  phiên bản (`revision_id`/`decision_version` hoặc `moderation_version`) của chính quyết định đó — kể
  cả khi tác phẩm đang riêng tư/bị bác hoặc bình luận đã bị gỡ.
- Với nhận xét còn được phép trả source, trường body_format là plain hoặc markdown. Khi phần thân bị ẩn, body_format là null. Trích đoạn dùng chữ hiển thị sau khi đã kiểm quyền.
- Khi bình luận đã bị gỡ, `comment_body` luôn là `null`; không trả trích đoạn hoặc phục hồi thân chữ đã xóa/gỡ. Không bao giờ trả tên/ID người duyệt hay ghi
  chú nội bộ.
- Runtime (`#348`): `reason = {code, message}`, cả hai có thể `null`. Tác phẩm: `code` là mã chính
  sách khi AI từ chối, `message` là lý do người duyệt đã ghi (admin/moderator) — đúng phần tác giả
  đã thấy ở trạng thái xuất bản; nguồn khác không có lý do. Bình luận: `message` là lý do người
  viết thấy theo MOD-04. `is_current = false` khi một quyết định mới hơn trên cùng revision/bình
  luận đã thay thế quyết định này (đảo quyết định); `can_appeal` chỉ `true` với quyết định hiện hành
  đủ điều kiện kháng nghị. Phiên bản `pending`/`needs_admin` hoặc lần duyệt bình luận trả `404`.

**Kết luận yêu cầu xem xét lại (#732).** Receiver giữ envelope v1, cùng đích
`work_moderation_decision` và khóa nhóm hiện hành theo revision/kết quả. Gateway trả
`summary.kind` là `work_appeal_upheld` hoặc `work_appeal_reversed` khi tìm được
kết luận trên đúng work/revision/decision của tác giả. Đích chi tiết xác thực chủ sở
hữu trả thêm `appeal: {id, original_decision_version}`; `decision_version` ở cấp ngoài
là phiên bản kết luận. Các trường này không nằm trong event hoặc rollup. Cả hai kết
luận tắt `action_required`. Không có sự kiện khi tiếp nhận hồ sơ, replay hoặc tự đóng.
Xóa tác phẩm làm đích chi tiết không khả dụng (404 no-store).

**Hiển thị Web R4 (#486).** Dòng quyết định tác phẩm có thể kèm
`target.revision_created_at` (RFC 3339 của đúng revision). Dòng phản hồi có thể kèm
`summary.reply_to_viewer` khi Gateway biết người nhận là người được trả lời trực tiếp hay chủ
chuỗi. Các trường này không đi vào event hoặc rollup. Reader mở đúng nhận xét bằng
`GET /works/{work_id}/discussion/public/comments/{comment_id}`, trả một `PublicRootThread`
cùng nhận xét đã duyệt còn hiện hành. Với đích là phản hồi, `preview` chỉ có phản hồi được
liên kết, root bị gỡ hiện anchor nếu còn hợp lệ. Cùng phép chiếu public, `404` khi đích không
còn đọc được và `no-store` trên mọi phản hồi.

### 2.5. Phân trang (`Cursor`) & Continuation hữu hạn (`T-06`)

- **Inbox (`T-06`):**
  - Danh sách sắp theo hoạt động mới nhất của nhóm còn hiệu lực; nhóm có thể đổi vị trí khi nhận
    rollup mới. Cursor phải ổn định qua rollup đổi vị trí (ràng buộc theo phiên + snapshot/tiêu chí
    sắp) và **không** được coi một trang candidate bị lọc quyền hoàn toàn là đã hết danh sách.
  - Phản hồi phân trang dùng trường `next_cursor` (khi còn candidate tiếp theo) và cờ
    `continuation_reason` (ví dụ `"more_items"` hoặc `"filtered_page_scan_bound"` nếu đã chạm ngân
    sách quét mà chưa gom đủ `limit` mục hợp lệ, cho phép client đọc tiếp bằng `next_cursor` thay vì
    nhầm là danh sách trống).
  - Bỏ qua toàn bộ item hết hiệu lực / mất quyền (`N4`); **tuyệt đối không** trả item mà Gateway
    không hydrate được quyền.
- **Inbox runtime — `T-06 / CHOICE-20 = A` (`#348`, `DESIGN_PROPOSED`):** mỗi trang đọc tối đa
  3 lô × 50 nhóm từ service (cursor keyset `(signal_seq, group_id)` giảm dần), mỗi lô một snapshot
  App với số câu lệnh cố định (5 truy vấn theo `ANY`, không N+1). Đủ `limit` mục thì `next_cursor`
  trỏ ngay sau mục cuối và `continuation_reason = "more_items"`; hết 3 lô mà chưa đủ thì
  `next_cursor` trỏ sau ứng viên cuối đã quét và `continuation_reason = "filtered_page_scan_bound"`
  (trang có thể rỗng nhưng chưa hết). `next_cursor = null` nghĩa là đã quét hết. Nhóm nhận tín hiệu
  mới nhảy lên đầu: không lặp lại ở các trang sau và hiện ở đầu khi tải lại trang đầu; thay đổi âm
  thầm (Read, membership) không đổi vị trí. Phương án B (projection eligibility) chưa cần: service
  đã bỏ đóng góp bình luận khi nhận invalidation, phần lọc còn lại ở Gateway là theo tác phẩm/epoch.
- **Danh sách người Thấm công khai (`P-08`):**
  - Tham số: `limit` `1..50` (mặc định `20`) và `cursor` `e1.<revision>.<position>`. Thứ tự là
    `work_endorsements.cursor_key` tăng dần: một UUID ngẫu nhiên cố định cho mỗi hàng (migration
    `20261201000000`), nên cursor không mang `PrincipalId` và bỏ Thấm rồi Thấm lại giữ nguyên vị
    trí. `total_count` là số thành viên `selected` hiện hành của revision đó.
  - Mỗi lần tải trang kiểm tra lại `publications.revision_id == requested_revision_id` và áp phép
    chiếu danh tính công khai hiện hành (`linked` | `deleted` | `unavailable`). Nếu revision hiện hành
    đã đổi sang revision công khai khác khi tiếp tục cursor hợp lệ, trả `409 revision_changed`.
    Khi bài không còn bản công khai, trả `404 not_found`. Yêu cầu trang đầu với revision cũ
    cũng trả `404`. Client bỏ các trang cũ khi mất quyền hoặc đổi revision.

### 2.6. Bảng mã lỗi chuẩn hóa

Runtime: snapshot/cursor sai, hết hạn hoặc của phiên khác trả `422 validation_failed`
(`field = up_to_snapshot | cursor`) mà không gọi service; `command_key` 1–128 ký tự ASCII in được.

| HTTP Status | Mã lỗi (`error.code`) | Khi nào trả & Bắt buộc với client |
| --- | --- | --- |
| `401` | `unauthenticated` | Gateway không giải được principal active vì thiếu phiên, phiên hết hạn/thu hồi, chưa gắn principal hoặc đã đình chỉ. Không cần phiên cho danh sách Thấm công khai. |
| `403` | `forbidden` / `principal_suspended` | Thiếu/sai `Origin` ở lệnh ghi trả `forbidden` trước khi resolve phiên. Standing fence phát hiện đình chỉ tại bước commit ghi trả `principal_suspended`. |
| `404` | `not_found` | Tác phẩm/revision không công khai (với danh sách Thấm), hoặc quyết định/đối tượng không tồn tại hoặc không thuộc quyền đọc của người gọi. |
| `409` | `revision_changed` | Revision công khai vừa thay đổi khi đang phân trang Thấm. |
| `422` | `validation_failed` / `idempotency_key_reused` | Sai cursor/limit/query, snapshot không hợp lệ cho hộp thư, version ngoài lịch sử nhóm, unknown field, hoặc tái sử dụng `command_key` với lệnh/tham số khác. |
| `503` | `dependency_unavailable` | Identity, App DB hoặc Notification Service không sẵn sàng / quá hạn. **Không bao giờ** thay bằng count `0` hay mảng rỗng. |

### 2.7. Hợp đồng hành vi client: Polling, Ẩn/Offline & Đổi tài khoản (bàn giao `#348` & Web)

Client Web (và CMP sau này) phải tuân các quy tắc điều phối sau trên nền API trên:
1. **Nhịp polling:** Khi người dùng đã đăng nhập và tab đang hiển thị + có mạng, poll endpoint count nhẹ
   mỗi **30–60 giây** (`K6`). **Không** tải trang inbox đầy đủ hay danh sách người Thấm công khai theo
   nhịp poll nền.
2. **Ẩn tab & Offline:** Khi tab ẩn (`visibilityState == "hidden"` / app nền) hoặc offline, tạm dừng
   polling nền; khi tab sáng lại hoặc kết nối trở lại, thực hiện kiểm tra lại có giới hạn + jitter
   (và exponential backoff khi nhận `503`/lỗi mạng).
3. **Đổi tài khoản / Đăng xuất (`A → B → A`):** Tăng generation phiên ở client; hủy bỏ hoặc bỏ qua
   mọi request đang bay, dữ liệu inbox, badge count và state `Read` của phiên trước. Với danh sách Thấm đang mở, bỏ các trang cũ, kiểm lại quyền đọc revision qua Gateway và tải trạng thái riêng (`own_state`) cho phiên mới hoặc khách.

---

### 2.8. Route Gateway đã triển khai (`#348`)

| Method & path (`/api/v1`) | Phiên | Ghi chú |
| --- | --- | --- |
| `GET /me/notifications/count` | Bắt buộc | §2.3; `no-store` |
| `GET /me/notifications?limit=1..50&cursor=` | Bắt buộc | §2.5; mặc định `limit = 20` |
| `POST /me/notifications/seen` | Bắt buộc + `Origin` | `{command_key, up_to_snapshot}` → `{seen_snapshot}` |
| `POST /me/notifications/read` | Bắt buộc + `Origin` | `{command_key, group_id, observed_group_version}` → `{group_id, group_version, is_read}` |
| `POST /me/notifications/mark-all-read` | Bắt buộc + `Origin` | `{command_key, up_to_snapshot}` → `{up_to_snapshot, groups_marked}` |
| `GET /me/notifications/decisions/works/{work_id}/revisions/{revision_id}/{decision_version}` | Bắt buộc | Chủ tác phẩm; khác `404` |
| `GET /me/notifications/decisions/comments/{comment_id}/{moderation_version}` | Bắt buộc | Người viết bình luận; khác `404` |
| `GET /works/{work_id}/revisions/{revision_id}/endorsers?limit=1..50&cursor=` | Không | `private, no-cache` + strong `ETag`; lỗi `no-store` |

“Bắt buộc” nghĩa là principal active giải từ cookie `__Host-vink_session` hoặc `Authorization:
Bearer`; thiếu là `401` trước mọi lời gọi service. `inbox_snapshot`/`as_of_snapshot` có dạng
`s1.<n>.<mac>` và `next_cursor` dạng `n1.<n>.<group>.<mac>`, với MAC HMAC-SHA-256 khóa bằng digest
credential của phiên, gắn principal và mục đích: token chỉ dùng được trong đúng phiên đã nhận (tab
khác cùng cookie vẫn dùng được; đổi tài khoản hay đăng nhập lại thì token cũ trả `422`). Lệnh ghi
kiểm standing (`principal::require_active`) ở App ngay trước khi gửi service; principal bị đình chỉ
nhận `403 principal_suspended` và service không nhận lệnh. Chưa cấu hình
`VINK_NOTIFICATIONS_INBOX_SOCKET` + `VINK_NOTIFICATIONS_SERVER_UID` thì mọi route riêng tư trả `503`.

## 3. Bộ ví dụ dữ liệu hợp đồng (dùng được ngoài Web)

Ví dụ 2–4 có bản JSON tại [notifications-examples.json](fixtures/notifications-examples.json):
test `vink-web` (`notifications::state`), `notifications-smoke.mjs` và specimen của app Preview
đọc file này. Test provider `notifications_examples_match_fixture` đối chiếu toàn bộ JSON với dữ liệu Gateway tuần tự hóa.

### Ví dụ 1 — Event Envelope liên dịch vụ (`#346` → `#347`) & Receipt

```json
{
  "event_id": "019a9b10-0001-7000-8000-000000000101",
  "event_type": "comment.reply.approved",
  "schema_version": 1,
  "source_owner": "discussion",
  "activation_epoch": 1,
  "source_order": 2,
  "publication_stamp": {"epoch": 1, "readable": true},
  "occurred_at": "2026-11-20T02:10:00Z",
  "actor_id": "11111111-1111-4111-8111-11111111111a",
  "recipients": [
    "22222222-2222-4222-8222-22222222222b",
    "33333333-3333-4333-8333-33333333333c"
  ],
  "target": {
    "kind": "work_comment_reply",
    "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    "root_id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
    "reply_context_kind": "reply",
    "reply_target_id": "cccccccc-cccc-4ccc-8ccc-cccccccccccc",
    "comment_id": "dddddddd-dddd-4ddd-8ddd-dddddddddddd",
    "moderation_version": 2
  },
  "semantic_kind": "approved",
  "action_required": false,
  "payload_digest": "e6f89afc584f2f9e4464294c5db85d852c4840a8cde79c891bfb038348ed26b6"
}
```

Ví dụ envelope **Thấm** (`Add` và `Remove` mang `source_order = accepted_order` của `work_endorsements`):

```json
{
  "event_id": "019a9b10-0002-7000-8000-000000000102",
  "event_type": "work.endorsement.tham.changed",
  "schema_version": 1,
  "source_owner": "endorsement",
  "activation_epoch": 1,
  "source_order": 4,
  "publication_stamp": {"epoch": 1, "readable": false},
  "occurred_at": "2026-11-20T02:11:12Z",
  "actor_id": "44444444-4444-4444-8444-44444444444d",
  "recipients": [
    "55555555-5555-4555-8555-55555555555e"
  ],
  "target": {
    "kind": "work_endorsement",
    "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    "revision_id": "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee"
  },
  "semantic_kind": "remove",
  "action_required": false,
  "payload_digest": "c922b2f3355c071bf1cf9fca5ac1ac73031b34579808a0aa87ce438e35859140"
}
```

Phản hồi ingestion của Notification Service về cho Relay (`#347` → `#346`):

```json
{
  "results": [
    {
      "event_id": "019a9b10-0001-7000-8000-000000000101",
      "status": "applied"
    },
    {
      "event_id": "019a9b10-0002-7000-8000-000000000102",
      "status": "already_applied"
    }
  ]
}
```

### Ví dụ 2 — Badge Count (`fresh`, `stale`, `503`)

```json
{
  "freshness": {
    "status": "fresh",
    "unseen_group_count": 3,
    "as_of_snapshot": "s1.42.cb2c19a8250f394e29a74ba138cc930c",
    "count_is_lower_bound": false,
    "max_staleness_seconds": 60
  }
}
```

```json
{
  "freshness": {
    "status": "stale",
    "last_known_count": 3,
    "count_is_lower_bound": false,
    "as_of_snapshot": "s1.42.cb2c19a8250f394e29a74ba138cc930c",
    "max_staleness_seconds": 60,
    "age_seconds": 35,
    "reason": "dependency_unavailable"
  }
}
```

```json
{
  "error": {
    "code": "dependency_unavailable",
    "message": "a required dependency is unavailable; retry later"
  }
}
```

### Ví dụ 3 — Trang Inbox, Typed Target & Lệnh `Seen`/`Read`/`MarkAllRead`

```json
{
  "inbox_snapshot": "s1.45.8db95ff8fb983ff4f4aa3338d4b27a30",
  "items": [
    {
      "group_id": "019a9b20-1111-7000-8000-000000000001",
      "group_version": 5,
      "type": "work.endorsement.tham.changed",
      "is_read": false,
      "is_unseen": true,
      "item_count": 0,
      "actor_count": 4,
      "actors_preview": [
        {
          "kind": "linked",
          "pen_name": "Lan Phương",
          "handle": "lan-phuong-12",
          "href": "/@lan-phuong-12"
        },
        {
          "kind": "linked",
          "pen_name": "Minh Khôi",
          "handle": "minh-khoi-08",
          "href": "/@minh-khoi-08"
        },
        {
          "kind": "deleted",
          "label": "Tài khoản đã xóa"
        }
      ],
      "target": {
        "kind": "work_endorsement",
        "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
        "revision_id": "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee",
        "work_title": "Chiều qua bến cũ"
      },
      "summary": {
        "kind": "work_tham_rollup",
        "action_required": false
      },
      "created_at": "2026-11-18T10:00:00Z",
      "updated_at": "2026-11-20T02:15:00Z",
      "expires_at": "2027-05-17T10:00:00Z"
    },
    {
      "group_id": "019a9b20-1111-7000-8000-000000000002",
      "group_version": 1,
      "type": "work.moderation.decided",
      "is_read": false,
      "is_unseen": false,
      "item_count": 1,
      "actor_count": 0,
      "actors_preview": [],
      "target": {
        "kind": "work_moderation_decision",
        "work_id": "ffffffff-ffff-4fff-8fff-ffffffffffff",
        "revision_id": "99999999-9999-4999-8999-999999999999",
        "decision_version": 3,
        "work_title": "Mùa gió chướng"
      },
      "summary": {
        "kind": "work_moderation_rejected",
        "action_required": true
      },
      "created_at": "2026-11-20T02:05:00Z",
      "updated_at": "2026-11-20T02:05:00Z",
      "expires_at": "2027-05-19T02:05:00Z"
    }
  ],
  "next_cursor": "n1.40.019a9b20111170008000000000000002.1f88f66f89354e9b9a187dc150d54ba6",
  "continuation_reason": "more_items"
}
```

Lệnh ACK idempotent (Gateway nhận principal từ phiên):

**Seen** khi mở chuông.

```json
{
  "command_key": "019a9b30-0001-7000-8000-000000000001",
  "up_to_snapshot": "s1.45.8db95ff8fb983ff4f4aa3338d4b27a30"
}
```

**Read** phiên bản dòng vừa bấm, kể cả khi mở đích lỗi.

```json
{
  "command_key": "019a9b30-0002-7000-8000-000000000002",
  "group_id": "019a9b20-1111-7000-8000-000000000002",
  "observed_group_version": 1
}
```

**Đọc tất cả** tới snapshot đang xác nhận.

```json
{
  "command_key": "019a9b30-0003-7000-8000-000000000003",
  "up_to_snapshot": "s1.45.8db95ff8fb983ff4f4aa3338d4b27a30"
}
```

Dòng bình luận gốc được duyệt kèm trích đoạn (`#365`), sau khi bình luận mới nhất của nhóm vừa
bị giữ lại nên đích lùi về bình luận hợp lệ trước đó:

```json
{
  "group_id": "019a9b20-1111-7000-8000-000000000003",
  "group_version": 12,
  "type": "comment.root.approved",
  "is_read": false,
  "is_unseen": true,
  "actor_count": 2,
  "item_count": 0,
  "actors_preview": [
    {"kind": "linked", "pen_name": "Minh Khôi", "handle": "minh-khoi-08", "href": "/@minh-khoi-08"},
    {"kind": "unavailable", "label": "Người đọc Vink"}
  ],
  "target": {
    "kind": "work_comment_thread",
    "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
    "comment_id": "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb",
    "moderation_version": 2,
    "work_title": "Chiều qua bến cũ"
  },
  "excerpt": {"text": "Câu thơ thứ hai làm tôi nhớ bến sông quê", "truncated": false},
  "summary": {"kind": "comment_root_rollup", "action_required": false},
  "created_at": "2026-11-20T01:00:00Z",
  "updated_at": "2026-11-20T02:30:00Z",
  "expires_at": "2027-05-19T01:00:00Z"
}
```

`summary.kind` runtime: `comment_root_rollup`, `comment_reply_rollup`, `work_tham_rollup`,
`comment_ung_rollup`, `work_moderation_approved`, `work_moderation_rejected`,
`comment_moderation_rejected`, `comment_moderation_removed`.

### Ví dụ 4 — Chi tiết quyết định riêng của người viết (`P-12A`, `P-11a/b`)

Tác phẩm bị từ chối cần xử lý:

```json
{
  "kind": "work_moderation_decision",
  "work_id": "ffffffff-ffff-4fff-8fff-ffffffffffff",
  "work_title": "Mùa gió chướng",
  "revision_id": "99999999-9999-4999-8999-999999999999",
  "decision_version": 3,
  "outcome": "rejected",
  "action_required": true,
  "reason": {
    "code": "safety_policy",
    "message": "Nội dung vi phạm chính sách an toàn cộng đồng ở khổ thứ ba."
  },
  "can_appeal": true,
  "is_current": true,
  "decided_at": "2026-11-20T02:05:00Z"
}
```

Tác phẩm được duyệt lại sau khi bị từ chối (`P-11b`):

```json
{
  "kind": "work_moderation_decision",
  "work_id": "ffffffff-ffff-4fff-8fff-ffffffffffff",
  "work_title": "Mùa gió chướng",
  "revision_id": "99999999-9999-4999-8999-999999999999",
  "decision_version": 4,
  "outcome": "approved",
  "action_required": false,
  "reason": {
    "code": "appeal_reversed",
    "message": "Phản đối được chấp nhận; phiên bản đã được duyệt lại."
  },
  "can_appeal": false,
  "is_current": true,
  "decided_at": "2026-11-20T02:20:00Z"
}
```

Bình luận bị kiểm duyệt gỡ (không phục hồi thân chữ đã gỡ, không lộ tên moderator/ghi chú nội bộ):

```json
{
  "kind": "comment_moderation_decision",
  "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "work_title": null,
  "comment_id": "77777777-7777-4777-8777-777777777777",
  "moderation_version": 4,
  "outcome": "removed",
  "action_required": false,
  "comment_body": null,
  "body_format": null,
  "reason": {
    "code": null,
    "message": "Bình luận chứa lời lẽ công kích cá nhân không phù hợp tiêu chuẩn cộng đồng."
  },
  "is_current": true,
  "decided_at": "2026-11-20T02:12:00Z"
}
```

### Ví dụ 5 — Danh sách người Thấm công khai có phân trang (`P-08 R3`)

Khách chưa đăng nhập đọc danh sách người đang Thấm của một bản công khai hiện hành (`Cache-Control:
private, no-cache`, kèm strong `ETag`; lấy từ `work_endorsements` + `public_author_attribution`, độc
lập hoàn toàn với `actors_preview` và tuổi 180 ngày của Notifications):

```json
{
  "work_id": "aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa",
  "revision_id": "eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee",
  "total_count": 27,
  "items": [
    {
      "author": {
        "kind": "linked",
        "pen_name": "Lan Phương",
        "handle": "lan-phuong-12",
        "href": "/@lan-phuong-12"
      }
    },
    {
      "author": {
        "kind": "deleted",
        "label": "Tài khoản đã xóa"
      }
    },
    {
      "author": {
        "kind": "unavailable",
        "label": "Người đọc Vink"
      }
    }
  ],
  "next_cursor": "e1.eeeeeeeeeeee4eee8eeeeeeeeeeeeeee.6f1e2d3c4b5a49788776655443322110"
}
```

Ví dụ thành viên cuối trang đã Thấm từ 10/03/2026 và vẫn giữ lượt Thấm vào 20/11/2026.
Dòng công khai còn hiệu lực sau khi inbox Notifications đã purge theo `P-08` và `P-13B`.

---

## 4. Bàn giao riêng sang giai đoạn Design & Web (`Epic AC-16` & `AC-17`)

Phần việc sau nằm ngoài phạm vi tài liệu `#345` và ngoài các lượt BE `#346`–`#348`, được bàn giao cho
giai đoạn Design/Web sau khi hợp đồng và API BE sẵn sàng:

1. **Lập LayoutSpec (`vink-layout-spec`, `vink-ui-design` — `Epic AC-16`):**
   - Vị trí và thao tác mở chuông trên từng cỡ màn hình do LayoutSpec xác định.
   - Popover/sheet/trang Inbox: dòng gom nhóm (`actors_preview <= 3`), phân biệt `unread`/`read`, nút
     “Đọc tất cả”, trạng thái trống/loading/lỗi/`stale`/`503` (không thành `0`/trống).
   - Màn chi tiết quyết định riêng (`P-12A`) cho tác phẩm & bình luận (tôn trọng `comment_body: null`, nhãn
     “Cần xử lý” đúng `P-11a`, lối đi sửa bài hoặc khiếu nại theo `MOD-10`).
   - Danh sách người Thấm công khai có phân trang (`P-08 R3`) trên Reader: preview tổng số + kích
     hoạt danh sách, tải thêm “Xem thêm”, xử lý `unlike` giữa trang / `409 revision_changed`, tách
     biệt khách và người có phiên.
2. **Triển khai Web & Kiểm thử trình duyệt (`vink-leptos-web` — `Epic AC-17`):**
   - Bộ điều phối polling 30–60 giây cho count nhẹ, dừng khi tab ẩn/offline, backoff/resume khi hồi
     phục, tăng generation hủy response muộn khi logout/đổi tài khoản (`A → B → A`).
   - Kiểm chứng Chrome headless: 320–1440px, Light/Dark, chữ 100%–200%, phím `Tab`/`Enter`/`Escape`,
     hit target `≥ 44×44` px, trả focus khi đóng sheet/dialog hoặc bấm “Xem thêm”, SSR chỉ trả dữ liệu được phép. Khách mở, tải thêm và thử lại danh sách Thấm trên revision công khai.
3. **Ngoài phạm vi Epic v1 (`DEFERRED`):** Giao diện CMP/native (`P-14A` chỉ giữ contract dữ liệu dùng
   lại được ở trên), kênh gửi quản trị thực tế (`P-05`), và Follow Notifications.

Ở chi tiết quyết định tác phẩm, `reason.message` là lý do của người duyệt hoặc lời nhắn evaluator đã lưu tại đúng work/revision/decision_version. Bản cũ có thể có `reason.code` và message null. Gateway giữ lời nhắn trong phép đọc riêng tư. Envelope, count, danh sách và các phép đọc công khai không mang lời nhắn.

## Web Push V1

Đặc tả #937 · [Owner và threat model](../../../../../docs/domains/notifications/web-push.md) ·
[Fixture](fixtures/web-push.contract.json). #938 mount route cho fixture local. Khả năng đăng ký mặc định tắt.

Kết luận giữ nguyên và đảo của #732 dùng cùng `work.moderation.decided` do Publication/Moderation
phát cho bản ghi `(work_id, revision_id, decision_version)` mới. Gateway chỉ chiếu nhãn kết luận
cho tác giả trong inbox. Kênh push dùng chung allowlist, payload trung tính, và đích `/thong-bao`
qua phiên Product hiện tại. Biên nhận chỉ xác nhận đã nộp hồ sơ. Các phiên bản quyết định độc lập
giữ điều kiện hiện hành. [Allowlist và định danh](../../../../../docs/domains/notifications/web-push.md#allowlist-v1).

Product API trả `Cache-Control: no-store` và dùng `application/protobuf` v1 theo quy ước HTTP.

| Đường dẫn dưới `/api/v1/me/notifications/push/` | Request → Response | Điều kiện |
| --- | --- | --- |
| `POST config` | `WebPushConfigRequest` → `WebPushConfig` | POST để browser same-origin gửi Origin. Config có thể cấp cookie installation, không cấp opt-in. |
| `POST register` | `WebPushRegisterRequest` → `WebPushBinding` | Opt-in rõ ràng, chưa có grant active và không gửi generation cũ. |
| `PUT update` | `WebPushUpdateRequest` → `WebPushBinding` | Cùng owner, installation và phiên; đúng generation. Rotation cần endpoint mới. |
| `POST revoke` | `WebPushRevokeRequest` → `WebPushBinding` | Cùng owner, installation và đúng generation. Có thể tắt khi khả năng gửi disabled. |

### VAPID key dùng để đăng ký hoặc thay subscription

`vapid_key` trong config là key đang nhận đăng ký mới tại môi trường đó. Gateway đối chiếu
version tại lúc commit. Nếu version đã đóng cửa sổ, trả `push_vapid_version_mismatch`; khi thiếu
key kế tiếp hợp lệ, trả `push_unavailable` cho lệnh tạo/thay subscription. Tắt push và đọc trạng
thái binding vẫn theo authority hiện hành. Binding còn hiệu lực có thể đang gửi với key đã ghim
từ cửa sổ trước. Việc xem config hay chuyển cửa sổ không tự tạo subscription hoặc thay key của
binding. Khi thiết bị cần đăng ký lại, thao tác người dùng lấy config hiện tại và tạo subscription
mới. Nếu vẫn bị từ chối, kết thúc lượt đăng ký và giữ inbox. [Phục hồi và giới hạn lưu](../../../../../docs/domains/notifications/web-push.md#giới-hạn-giữ-tag-endpoint-và-cửa-sổ-khóa).

Mọi route yêu cầu đúng một Origin Product, một `X-Vink-Notification-Scope` và phiên browser Product
đang đủ điều kiện qua cookie host-only. Product bearer, Staff-only và credential mơ hồ bị từ chối. Scope installation mờ sống tối đa 5 phút và ràng buộc owner, installation,
session, môi trường, epoch và revision. Config chỉ trả binding được phép đọc, VAPID public key P-256
uncompressed theo version/môi trường chỉ có khi `AVAILABLE`. Capability thiếu, lạ, disabled hoặc
recovering đều chặn đăng ký. Mọi request phải có `contract_version = 1`; thêm field tùy chọn theo quy
trình tương thích Protobuf. Body tối đa 4096 byte, endpoint tối đa 2048 byte, p256dh 65 byte là điểm
P-256 uncompressed hợp lệ, auth 16 byte, và tối đa 8 installation active mỗi recipient/môi trường.

Command key 1–128 ký tự ASCII in được, receipt 7 ngày trong scope authority. Retry chính xác gồm
cùng thao tác, subscription chuẩn hóa và expected binding generation; token được đổi khi hết hạn,
cùng authority. Chỉ trả receipt khi fence kết quả còn đúng và epoch/phiên chưa đổi. Mismatch key
bị từ chối; revoke không phụ thuộc quota đăng ký.

| Phản hồi | Nghĩa |
| --- | --- |
| `401 unauthenticated`, `403 forbidden` | Phiên/scope hoặc Origin không hợp lệ. |
| `404 push_binding_not_found` | Cùng câu trả lời cho binding ngoài scope hoặc không tồn tại. |
| `409 push_binding_changed`, `push_vapid_version_mismatch`, `push_subscription_conflict` | Fence hoặc key đã đổi, hoặc không thể cấp subscription. Đọc config và yêu cầu lại opt-in khi cần. |
| `413 payload_too_large`; `422 push_unsupported_version`, `push_scope_mismatch`, `idempotency_key_reused` | Body quá lớn, version hoặc scope không phù hợp, hoặc lặp command key với nội dung khác. |
| `429 push_quota_exceeded`; `503 push_unavailable` | Hạn admission hoặc capability/authority tạm không khả dụng. |

Lỗi dùng Product `ErrorEnvelope` với thông điệp cố định. Error, binding ACK và config không chứa endpoint,
keys của subscription, dữ liệu owner khác hay credential.
