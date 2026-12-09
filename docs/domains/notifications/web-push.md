# Web Push V1 · đề xuất #937

[Delta của #305](https://github.com/loveoverflowcom/vink/issues/305) · [Epic #936](https://github.com/loveoverflowcom/vink/issues/936) · [Product HTTP](../../../services/vink-app/contracts/http/v1/notifications.md#web-push-v1) · [Notifications RPC](../../../services/vink-notifications/contracts/rpc/v1/README.md#web-push-v1)

## Phạm vi và quyền duyệt

Tại `develop@68c77bc7`, `VDR-NOTIFICATIONS@r3` và `VDR-NOTIFICATIONS-CONTRACT@r3` là hai proposal #732 về kết luận yêu cầu xem xét lại. Registry trả `current = null` và `PENDING` cho cả hai. Phạm vi inbox của brief #305 và hiện trạng triển khai có nguồn riêng. Các đề xuất Web Push có ID riêng và chờ chủ sản phẩm Mạnh xác nhận đúng revision và digest theo [quy trình signoff](../../decisions/README.md#ghi-signoff-của-chủ-sản-phẩm).

| Yêu cầu #305 | Delta đề xuất cho kênh Web Push |
| --- | --- |
| NOTIF-01–03 | Một công tắc từng thiết bị. Sau opt-in, dùng tín hiệu nhận xét gốc và phản hồi đã duyệt, cùng quyết định kiểm duyệt hiện hữu liên quan chính người nhận. Loại cùng người gửi và gộp recipient trùng của tương tác vẫn theo inbox. Mạnh chọn đưa cả kết luận giữ nguyên và đảo của #732 vào allowlist ngày 09/12/2026. Việc tiếp nhận chỉ có biên nhận. Bản ghi revision/digest Web Push còn chờ duyệt. |
| NOTIF-04–06 | Theo từng tín hiệu mới thật sự của nhóm. Thấm/Ưng mặc định tắt; Follow/Admin hoãn. Push độc lập badge, Seen, Read và xác nhận snapshot. |
| NOTIF-07–08 | Màn khóa đề xuất một câu “Bạn có thông báo mới”. Đích cố định `/thong-bao` trên Product origin. Gateway áp dụng quyền của phiên hiện tại, bao gồm khi trình duyệt đổi tài khoản hoặc mở khi offline rồi kết nối lại. Đường đọc Thấm công khai giữ quyền guest hiện hành. |
| NOTIF-09–10 | Tuổi inbox giữ theo #305. Push có mốc activation, thời hạn ngắn riêng và cổng phục hồi. Hợp đồng Product Protobuf tách khỏi DOM, private RPC tách khỏi Product và Staff wire. |

Trạng thái sản phẩm: push OS đang `DEFERRED`, đề xuất Web Push `PENDING`. Trạng thái kiến trúc: đề xuất `PENDING`. #937 cung cấp wire, catalog và fixture tổng hợp. Router hiện tại từ chối vì chưa mount; fixture tạo được phản hồi thành công của hợp đồng tương lai. Phạm vi triển khai và bằng chứng runtime do các lát sau sở hữu.

## Allowlist V1

| Event inbox v1 | Điều kiện tạo tín hiệu push |
| --- | --- |
| `comment.root.approved`, `comment.reply.approved` | Nhận xét đã được duyệt và đủ quyền hiển thị. Người nhận theo quy tắc hiện hành của inbox. |
| `work.moderation.decided` | Quyết định kiểm duyệt tác phẩm hợp lệ cho chủ tác phẩm. Gồm cả giữ nguyên và đảo kết luận #732. |
| `comment.moderation.adverse` | Quyết định từ chối/gỡ do kiểm duyệt hợp lệ cho chính người viết nhận xét. |
| Thấm, Ưng | Mặc định tắt. |
| Follow, Admin | Hoãn. |

[Publication/Moderation](../../../services/vink-app/src/persistence/moderation_write.rs) là owner của
`work.moderation.decided`. `appeals::conclude` ghi kết luận và `resulting_decision_version` đồng transaction
với `write_decision`; producer phát một envelope v1 theo phiên bản kết quả của bản ghi lịch sử mới.
Giữ nguyên cũng tăng phiên bản dù verdict giống quyết định gốc. Tiếp nhận, nộp lại, tự đóng, callback
trễ và reaffirmation thông thường không tạo tín hiệu push. [Nguồn kết luận](../../../services/vink-app/src/persistence/appeals.rs) · [#732](https://github.com/loveoverflowcom/vink/issues/732).

Gateway dựa trên nối đúng work/revision/version và hồ sơ để chiếu `work_appeal_upheld` hoặc
`work_appeal_reversed` cho tác giả. Hai nhãn chỉ dùng trong phần đọc inbox. Push giữ cùng một event và payload trung tính. Dùng chung payload `{"v":1}` và click `/thong-bao`.
[Nguồn phép đọc](../../../services/vink-app/src/persistence/notification_reads.rs).

## Authority và subscription

- Gateway xác minh Product browser session và standing tại Identity/App, Origin Product chính xác và một `X-Vink-Notification-Scope` khớp phiên. Cookie installation host-only, Secure, HttpOnly, Path=/ do Gateway cấp. Cookie định danh installation trên đúng Product origin và môi trường. Browser không gửi recipient, session authority, ID đối tượng để sửa tùy ý hoặc URL click.
- Notifications sở hữu binding. Khóa logic là `(environment, installation)`; mỗi khóa có tối đa một binding đang hoạt động và một chủ đã xác thực. Binding mang recipient, tham chiếu phiên có thể kiểm tra/thu hồi, generation, mốc kích hoạt, expiry và VAPID key version. Endpoint là địa chỉ chuyển phát bí mật, được giữ duy nhất trong môi trường bằng tag có khóa và chống tái sử dụng qua owner. Thông tin nghiệm thu chế độ browser gồm script/scope chuẩn. Chỉ kiểm được tọa độ khai báo và cookie/phiên ở server, nên tính độc nhất và fence vẫn bắt buộc.
- Chọn subscription mới khi đổi chủ hoặc opt-in lại sau khi grant đã bị vô hiệu. Client chủ động unsubscribe và subscribe lại dưới tài khoản hiện tại. Server từ chối chuyển một endpoint đã thấy sang grant khác trong cửa sổ giữ tag. Hết cửa sổ, việc cấp lại phải qua điều kiện về key ở mục thời hạn lưu. Lặp đúng command còn hiệu lực trả receipt. Lựa chọn giữ subscription qua đổi chủ đòi proof độc lập gắn endpoint với installation, phiên và challenge một lần, đồng thời CAS generation. Browser permission, VAPID public key và việc biết endpoint chưa cung cấp proof đó. Ngay cả VAPID subscription restriction xác thực application server, nó không cấp authority của tài khoản Vink. [RFC 8292 §4](https://www.rfc-editor.org/rfc/rfc8292.html#section-4).
- Config trả revision mờ và token ngắn hạn ràng buộc với Product session, installation, environment, epoch và revision hiện tại. Các lệnh có command key cùng token, CAS tại Notifications; update/revoke thêm binding generation. Request trước khi logout hay đổi chủ bị chặn cả khi A → B → A. Dùng config mới nếu revision hoặc key version đổi, không tự đăng ký lại. Kiểm caller và current authority trước khi trả receipt; retry trong cùng scope có hiệu lực không phát sinh grant mới. Rate-limit/quota áp dụng sau lookup receipt hợp lệ, revoke không phụ thuộc quota đăng ký. Nhận diện bản ghi của installation/owner khác như bản ghi không tồn tại.

## Giao dịch ingest và giao hàng

Chọn một intent trên `(epoch, recipient, group_id, signal_version)` của tín hiệu mới. Biên nhận ingest, rollup và mọi intent bắt buộc đồng commit trong Notifications DB. Lỗi ghi intent rollback toàn bộ giao dịch sự kiện, kể cả rollup của các recipient khác. Relay chỉ nhận ACK của ingest. Provider I/O nằm sau commit. Đọc [store::approval](../../../services/vink-notifications/src/store.rs) cho trường hợp một recipient được cập nhật và một recipient bỏ qua vì stale: lấy danh sách thay đổi từ từng mutation, không dùng effect tổng của envelope.

**Định danh quyết định tác phẩm.** Ngoài khóa theo tín hiệu, dùng một ràng buộc duy nhất theo
`(environment, recipient, work_id, revision_id, decision_version)` cho `work.moderation.decided`.
Đối chiếu version với `source_order` của envelope v1 đã xác minh. Dùng phiên bản kết luận đã commit,
kể cả khi giữ nguyên và cùng verdict với quyết định bị phản đối. Không lấy `appeal_id`, phiên bản
bị phản đối, verdict, `event_id`, nhãn summary, nhóm, signal version hoặc epoch làm thành phần
định danh quyết định. Claim khóa và intent nguyên tử cùng receipt + rollup. Hai tín hiệu hợp lệ
mô tả cùng bản ghi đã commit dùng chung khóa dù tới khác thứ tự, race hoặc có event ID khác.
Không mở đường vào riêng cho alias từ Gateway. Dữ liệu mâu thuẫn với quyết định nguồn không được
dùng để tạo nghĩa vụ. Lỗi hoặc rollback chưa chiếm được khóa bền vững.

Không dùng high-water của `decision_version` hay một khóa theo verdict làm bộ lọc push. Hai phiên
bản quyết định khác nhau, hai revision khác nhau hoặc quyết định riêng của người nhận khác giữ
nghĩa vụ độc lập khi mỗi tín hiệu vẫn hợp lệ, còn mới và qua kiểm authority. Collapse có thể gộp
job **đang chờ** theo nhóm, sau khi xác lập nghĩa vụ. Việc gửi lại sau mất ACK của transport vẫn là
vấn đề delivery và tuân thời hạn. Recovery không backfill sau đổi epoch. [Fixture định danh quyết định](../../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.decision-intents.json).

| Phương án | Ghi trong ingest | Hệ quả cần kiểm |
| --- | --- | --- |
| Job theo binding snapshot | Số binding đủ điều kiện cho từng tín hiệu recipient đã đổi | Snapshot rõ. Một event reply với hai người nhận và hai thiết bị mỗi người đến bốn job. Vẫn phải kiểm revoke, generation và quyền trước gửi. |
| Intent theo recipient/group/version rồi fan-out | Một intent cho mỗi recipient thật sự được cập nhật, tối đa hai trong ví dụ trên; lúc fan-out tối đa bốn job | I/O liên quan binding hoãn khỏi ingest. Cần cursor có hạn, mốc activation và epoch bền vững; fan-out/retry phải idempotent. Nếu một người stale, chỉ một intent. |

- Registration/rotation và cập nhật inbox cấp activation watermark theo thứ tự commit trên cùng khóa recipient. Trước fan-out, binding phải có activation watermark nhỏ hơn sequence của tín hiệu và đã opt-in trước thời điểm nghiệp vụ xảy ra. Chỉ lấy đúng generation đang active và cùng epoch. Điều kiện kép chặn cả opt-in sau ingest và sự kiện đã xảy ra trước opt-in nhưng relay đến muộn.
- Bỏ tín hiệu replay/recovery, stale, duplicate, digest mismatch, late, noted, reconcile, invalidation và cập nhật không mới. Freshness đề xuất 300 giây từ `occurred_at` lấy từ envelope đã xác minh. Dùng hạn tuyệt đối nhỏ nhất của freshness, expiry của quyền/binding và expiry của nhóm; retry giữ nguyên hạn. Không gửi nếu đã hết hạn. TTL provider là số giây còn lại, tối đa 300, với chính sách [RFC 8030 §5.2](https://www.rfc-editor.org/rfc/rfc8030.html#section-5.2).
- Fan-out có khóa duy nhất theo intent và binding generation. Collapse chỉ cho tín hiệu đang chờ của cùng binding generation và nhóm. Giữ signal version mới nhất đủ điều kiện cùng deadline riêng của nó. Topic gửi provider dùng tag mờ tối đa 32 ký tự base64url, với khóa môi trường và generation; không đưa ID Vink ra ngoài. Timeout/ACK mất có thể tạo gửi lặp trong thời hạn. [RFC 8030 §5.4](https://www.rfc-editor.org/rfc/rfc8030.html#section-5.4).
- Worker kiểm lại epoch hiện hành, phiên, standing, owner, generation, TTL và quyền của tín hiệu từ Gateway/owner trước từng lần bàn giao transport. Mất nguồn authority thì hoãn trong TTL hoặc bỏ. Logout/switch, phiên bị thu hồi/hết hạn, mất standing, xóa tài khoản, revoke thiết bị, subscription hết hạn hoặc provider báo invalidation đều khóa grant; chỉ update/revoke đúng generation mới được ảnh hưởng grant. Logout phải ghi deny fence có hiệu lực trước ACK; xóa tài khoản áp dụng deny fence trước khi xóa vật liệu chuyển phát và làm sạch hàng đợi. Khôi phục standing hoặc đăng nhập lại cần opt-in mới. Quyền có thể đổi sau lần kiểm cuối và provider có thể đã nhận bản tin; vì vậy payload trung tính và click luôn xác minh lại.
- Sau restore/replay, đóng cổng push cho tới khi có epoch mới được xác nhận từ bên ngoài snapshot Notifications và authority hiện hành đã đối soát. Old bindings/jobs/receipt không thể mở cổng; opt-in mới sau mốc kích hoạt. Recover inbox theo runbook hiện hành; bật/tắt push không đổi nghĩa ACK/count/inbox.

## Mô hình đe dọa và kiểm chứng

| Bề mặt | Điều kiện và bằng chứng |
| --- | --- |
| Browser chung hoặc request đến muộn | Fixture Product guest, Staff, Origin/scope, cross-owner và lệnh trễ; model có hai recipient, late opt-in, revoke rồi A→B→A, duplicate, restore. Runtime lifecycle, commit fence và race cần PostgreSQL/Identity ở lát tiếp theo. |
| Dữ liệu lưu, backup, log | Endpoint, p256dh, auth secret và installation/session token chỉ trong biên được cấp quyền. Mã hóa vật liệu chuyển phát khi lưu bằng khóa tách khỏi DB/backup, giải mã có scope, log chỉ outcome và ID vận hành mờ. Xóa ciphertext và liên kết khi thu hồi/xóa tài khoản. Tag chống tái sử dụng tách liên kết với tài khoản; thời hạn giữ và điều kiện xóa theo phương án chờ duyệt bên dưới. Không ghi key tài khoản/VAPID private key, raw endpoint, secrets, token, nội dung, recipient hoặc path chứa ID vào telemetry. |
| Egress | Lát transport thực thi allowlist provider theo môi trường, HTTPS có chứng thư hợp lệ, chặn redirect và kiểm đích mạng tại connect; fail closed nếu DNS/route hoặc cấu hình không xác minh được. PR này chỉ dùng địa chỉ .invalid giả, không gửi request. |
| Màn khóa và click | Payload V1 chỉ có `{"v":1}` (copy nằm trong Product), không title/tên tác giả, actor count, loại sự kiện, trích đoạn, ID, reason hoặc URL từ dữ liệu. Service Worker chỉ mở `/thong-bao` cố định trên cùng origin. `accepted_by_provider`, OS đã hiển thị, click/open và Seen/Read là các kết quả độc lập; contract này không ghi nhận OS đã hiện. |

### Giới hạn giữ tag endpoint · chờ duyệt

Giữ tag HMAC theo môi trường, bỏ liên kết chủ/installation sau khi thu hồi. Hai lựa chọn là giữ
đến khi chứng minh endpoint đã hết hiệu lực, có thể vượt thời hạn dự kiến, hoặc giới hạn thời gian
và đóng phạm vi gửi nếu chưa xác lập được fence. Đề xuất giới hạn **30 ngày kể từ lúc thu hồi**
và xóa sớm khi có bằng chứng hết hiệu lực. Không dùng hết thời hạn lưu làm bằng chứng endpoint
cũ an toàn để cấp lại.

Nếu tới hạn mà chưa chứng minh endpoint đã hết hiệu lực, ngừng gửi bằng key version cũ và đóng
admission/gửi cho phạm vi bị ảnh hưởng trước khi xóa tag đúng hạn. Chỉ mở lại khi transport
chứng minh subscription cũ bị ràng buộc với key cũ và không thể giao qua key version mới hoặc có
fence tương đương. Việc nghỉ key có thể yêu cầu thiết bị liên quan opt-in lại với subscription mới.
Cần Mạnh duyệt giới hạn và tác động re-opt-in, và cần kiểm transport chứng minh điều kiện này
trước khi bật. Trường hợp chưa chứng minh được giữ phạm vi đó đóng.

## Product origin, asset và baseline Web

Dành một registration Product tại `/vink-service-worker.js`, scope `/`, cùng Product origin. URL entry ổn định trên asset inventory và kiểm update/rollback, không rơi vào HTML fallback của SPA. Lối vào dựa trên hướng standalone của [#504](https://github.com/loveoverflowcom/vink/issues/504); [#204](https://github.com/loveoverflowcom/vink/issues/204) dùng lại registration khi bổ sung offline shell, không tạo cache riêng chứa response phiên/inbox hoặc đăng ký chồng scope. Staff và preview origin không thuộc hợp đồng này. Script và asset rollout thuộc các lát sau.

Trước PR 4, khóa SHA, browser/OS, thiết bị, corpus và điều kiện mạng theo [baseline Web](../../engineering/web-performance-baseline.md). Lấy số byte nén JS/WASM trên đường khởi động và thời gian đến inbox dùng được trên cùng build Product. Tách profile cold (cache rỗng) và warm (cùng release, cache nóng), ghi mẫu p50/p95 và số mẫu, kiểm cả push chưa bật và sau khi đăng ký bằng fake tại lát Web. Ghi dataset, cache state, transport và startup của registration; chốt ngân sách từ baseline thực đo. #937 chưa đo và chưa có kết quả browser, OS hay production.
