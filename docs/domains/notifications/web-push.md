# Web Push V1 · hợp đồng #937

[Delta của #305](https://github.com/loveoverflowcom/vink/issues/305) · [Epic #936](https://github.com/loveoverflowcom/vink/issues/936) · [Product HTTP](../../../services/vink-app/contracts/http/v1/notifications.md#web-push-v1) · [Notifications RPC](../../../services/vink-notifications/contracts/rpc/v1/README.md#web-push-v1)

## Phạm vi và quyền duyệt

Tại base `develop@c066e890`, `VDR-NOTIFICATIONS@r3` và `VDR-NOTIFICATIONS-CONTRACT@r3` là hai proposal #732 về kết luận yêu cầu xem xét lại. Registry trả `current = null` và `PENDING` cho cả hai. Phạm vi inbox của brief #305 và hiện trạng triển khai có nguồn riêng. [Product r2](../../decisions/signoffs/notifications/VDR-NOTIFICATIONS-WEB-PUSH.r2.toml) có signoff theo ủy quyền của Mạnh. [Contract r3](../../decisions/signoffs/notifications/VDR-NOTIFICATIONS-WEB-PUSH-CONTRACT.r3.toml) có signoff theo lời duyệt trực tiếp ngày 09/12/2026.

| Yêu cầu #305 | Delta đề xuất cho kênh Web Push |
| --- | --- |
| NOTIF-01–03 | Một công tắc từng thiết bị. Sau opt-in, dùng tín hiệu nhận xét gốc và phản hồi đã duyệt, cùng quyết định kiểm duyệt hiện hữu liên quan chính người nhận. Loại cùng người gửi và gộp recipient trùng của tương tác vẫn theo inbox. Mạnh chọn đưa cả kết luận giữ nguyên và đảo của #732 vào allowlist ngày 09/12/2026. Việc tiếp nhận chỉ có biên nhận. Product r2 đã có signoff theo revision và digest. |
| NOTIF-04–06 | Theo từng tín hiệu mới thật sự của nhóm. Thấm/Ưng mặc định tắt; Follow/Admin hoãn. Push độc lập badge, Seen, Read và xác nhận snapshot. |
| NOTIF-07–08 | Màn khóa đề xuất một câu “Bạn có thông báo mới”. Đích cố định `/notifications` trên Product origin. Gateway áp dụng quyền của phiên hiện tại, bao gồm khi trình duyệt đổi tài khoản hoặc mở khi offline rồi kết nối lại. Đường đọc Thấm công khai giữ quyền guest hiện hành. |
| NOTIF-09–10 | Tuổi inbox giữ theo #305. Push có mốc activation, thời hạn ngắn riêng và cổng phục hồi. Hợp đồng Product Protobuf tách khỏi DOM, private RPC tách khỏi Product và Staff wire. |

Product r2 là `PRODUCT_CONFIRMED` và Contract r3 là `ACCEPTED` trong registry. Web Push chưa được bật production. #937 cung cấp wire, catalog và fixture tổng hợp. #938 mount route và cung cấp fixture runtime local qua App, Identity và Notifications. [Cách chạy fixture](../../../services/vink-notifications/README.md#fixture-web-push-local-938).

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
`work_appeal_reversed` cho tác giả. Hai nhãn chỉ dùng trong phần đọc inbox. Push giữ cùng một event và payload trung tính. Dùng chung payload `{"v":1}` và click `/notifications`.
[Nguồn phép đọc](../../../services/vink-app/src/persistence/notification_reads.rs).

## Authority và subscription

- Gateway xác minh Product browser session và standing tại Identity/App, Origin Product chính xác và một `X-Vink-Notification-Scope` khớp phiên. Cookie installation host-only, Secure, HttpOnly, Path=/ do Gateway cấp. Cookie định danh installation trên đúng Product origin và môi trường. Browser không gửi recipient, session authority, ID đối tượng để sửa tùy ý hoặc URL click.
- Notifications sở hữu binding. Khóa logic là `(environment, installation)`; mỗi khóa có tối đa một binding đang hoạt động và một chủ đã xác thực. Binding mang recipient, tham chiếu phiên có thể kiểm tra/thu hồi, generation, mốc kích hoạt, expiry và VAPID key version. Endpoint là địa chỉ chuyển phát bí mật, được giữ duy nhất trong môi trường bằng tag có khóa và chống tái sử dụng qua owner. Thông tin nghiệm thu chế độ browser gồm script/scope chuẩn. Chỉ kiểm được tọa độ khai báo và cookie/phiên ở server, nên tính độc nhất và fence vẫn bắt buộc.
- Chọn subscription mới khi đổi chủ hoặc opt-in lại sau khi grant đã bị vô hiệu. Client chủ động unsubscribe và subscribe lại dưới tài khoản hiện tại. Server từ chối chuyển endpoint đang có grant hoặc còn tag sang grant khác. Sau purge, khóa nhận đăng ký mới và ràng buộc VAPID đã kiểm chứng bảo vệ khỏi gửi vào subscription cũ. Lặp đúng command còn hiệu lực trả receipt. Lựa chọn giữ subscription qua đổi chủ đòi proof độc lập gắn endpoint với installation, phiên và challenge một lần, đồng thời CAS generation. Browser permission, VAPID public key và việc biết endpoint chưa cung cấp proof đó. Ngay cả VAPID subscription restriction xác thực application server, nó không cấp authority của tài khoản Vink. [RFC 8292 §4](https://www.rfc-editor.org/rfc/rfc8292.html#section-4).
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
| Màn khóa và click | Payload V1 chỉ có `{"v":1}` (copy nằm trong Product), không title/tên tác giả, actor count, loại sự kiện, trích đoạn, ID, reason hoặc URL từ dữ liệu. Service Worker chỉ mở `/notifications` cố định trên cùng origin. `accepted_by_provider`, OS đã hiển thị, click/open và Seen/Read là các kết quả độc lập; contract này không ghi nhận OS đã hiện. |

### Giới hạn giữ tag endpoint và cửa sổ khóa

Khi thu hồi, đóng grant cùng generation và xóa endpoint, vật liệu mã hóa và liên kết chủ ở kho
phục vụ hiện hành. Giữ tag HMAC theo môi trường tối đa **30 ngày kể từ lúc thu hồi**, độc lập với
tuổi nhóm inbox và hạn retry. Retry không kéo dài thời hạn. Restore phải kiểm lại deny fence hiện
tại và giữ hạn gốc. Bản sao lưu không được dùng để khôi phục quyền gửi cho grant đã thu hồi.

| Phương án | An toàn và tác động |
| --- | --- |
| Chờ xác nhận hết hiệu lực rồi ngừng gửi bằng khóa chung như r2 | Có thể giữ an toàn khi provider chưa xác nhận endpoint chết. Một endpoint mồ côi có thể làm nhiều binding cùng khóa mất gửi hoặc phải opt-in lại. Thời điểm mở lại phụ thuộc vào thao tác vận hành và bằng chứng toàn phạm vi. |
| Đóng nhận đăng ký theo lịch, giữ quyền gửi cho binding cũ còn hợp lệ | Phương án đã duyệt ở r3. Mỗi môi trường có một key nhận đăng ký mới hoặc thay subscription tại một thời điểm. Những key cũ chỉ còn gửi đúng binding đã ghim. Một endpoint mồ côi không quyết định trạng thái key chung. |
| Đợi hết hạn browser hoặc gửi challenge riêng theo endpoint | Browser có thể không công bố hạn. Challenge cần luồng chứng minh quyền sở hữu endpoint và xử lý giao/hiển thị riêng. V1 giữ gate provider cho phương án cửa sổ khóa. [Push API](https://www.w3.org/TR/push-api/#dom-pushsubscription-expirationtime). |

**Trước khi xóa tag.** Từ chối dùng lại endpoint đang có grant khác hoặc đang được bảo vệ bởi tag.
Xác minh authority, generation và admission version trong giao dịch. Dùng cặp khóa mới độc lập
cho từng cửa sổ nhận đăng ký **tối đa 28 ngày**, chỉ công bố public key khi cửa sổ mở, và khóa
cửa sổ theo thời gian do server xác minh. Có thể chuẩn bị khóa riêng trước, nhưng public key vẫn
chưa phục vụ qua config hay đường thử khác. Config cũ hết hiệu lực khi cửa sổ đóng, dù token chưa
hết hạn. Exact retry grant còn hiệu lực chỉ đọc receipt của lệnh đã commit. Cấu hình cửa sổ và
trạng thái đóng nhận đăng ký nằm ngoài snapshot Notifications, không được mở lùi khi restore.

**Sau khi xóa tag.** Cửa sổ đăng ký của mọi key đã công bố tới lúc thu hồi kết thúc trước ngày
thứ 30. Subscription cũ có thể vẫn hoạt động dưới key cũ ở provider nhưng mọi grant mới chỉ ghim
key đang nhận đăng ký. Transport gửi bằng đúng một key của binding và không thử key khác sau
lỗi. Tuyến provider phải bảo đảm địa chỉ cũ còn sống không thể đổi sang ràng buộc key mới mà vẫn
là chính subscription đó, và từ chối cả địa chỉ không ràng buộc lẫn địa chỉ ràng buộc key khác.
Chỉ một hostname hoặc version do client cung cấp không đủ để kết luận tuyến đã đạt. Nếu không
xác minh được tính chất này cho phạm vi địa chỉ được chấp nhận, giữ tuyến chưa bật. RFC quy định
kiểm key cho subscription đã được ràng buộc. [RFC 8292 §4](https://www.rfc-editor.org/rfc/rfc8292.html#section-4).

**Phục hồi thiết bị.** Khi còn tag, trả refusal của registration trước khi bàn giao transport.
Sau purge, provider phải từ chối trước giao nếu subscription cũ được trình với version mới.
Chỉ lúc xác định được lỗi của chính endpoint mới cập nhật trạng thái để đăng ký lại, theo đúng
binding generation. Lỗi xác thực chưa phân loại được dừng lần thử theo hạn hiện hành, giữ trạng
thái các binding khác và không thử khóa cũ. Khi người dùng chủ động chọn đăng ký lại, đọc config
mới, hủy subscription cũ trong browser và tạo subscription mới bằng public key đang nhận đăng ký,
rồi gửi một lệnh mới. Nếu browser chưa thể tạo subscription mới hoặc máy chủ vẫn từ chối, kết thúc
lượt đăng ký và giữ hộp thư hoạt động. Cookie mới, việc bật/tắt và kết quả hủy từ browser không
chứng minh provider đã vô hiệu hóa địa chỉ.

**Bàn giao vận hành V1.** Cấp key mới qua cấu hình do vận hành quản lý, không tự xoay khóa. Mỗi
subscription ghim đúng một `key_id`. Runtime giữ tối đa hai cặp khóa trong một môi trường, gồm
khóa hiện hành và tối đa một khóa đang chờ rút. Khi cửa sổ khóa hiện hành đóng, chỉ chuyển sang
key kế tiếp nếu sau chuyển vẫn giữ đủ khóa cho mọi binding hợp lệ trong giới hạn hai cặp. Rút
khóa cũ sau khi mọi binding liên quan đã thay subscription, hết hiệu lực hoặc có xác nhận đủ
căn cứ để ngừng gửi an toàn, gồm cả công việc giao hàng còn có thể dùng khóa đó.

Nếu đến hạn 28 ngày mà khóa đang chờ rút vẫn cần thiết và chưa thể nhận key mới trong giới hạn
hai cặp, để cửa sổ đăng ký đóng. Môi trường tạm dừng đăng ký mới hoặc thay subscription đến khi
vận hành có thể đưa key kế tiếp vào an toàn. Các binding đã cấp còn hợp lệ tiếp tục gửi bằng key
đã ghim. Không nạp khóa thứ ba hoặc gia hạn cửa sổ để tránh khoảng dừng. Trước rollout, cần diễn
tập cả ca rút key an toàn và ca cả hai key vẫn cần ở mốc 28 ngày, với dấu hiệu vận hành phân biệt
admission đang đóng và gửi vẫn hoạt động.

Fixture mô hình kiểm cửa sổ, purge, lỗi cục bộ, nhận lại và binding khác giữ khả năng gửi. #938
cần chứng minh CAS khi chuyển cửa sổ, atomicity khi thu hồi, xóa tag đúng hạn và restore không mở
lùi. #939 cần chứng minh phạm vi browser/provider đủ điều kiện, từ chối sai/thiếu ràng buộc trước
giao và không thử key khác. RFC không chứng minh cấu hình của provider cụ thể. [Fixture](../../../services/vink-notifications/contracts/rpc/v1/fixtures/web-push.key-lifecycle.json).

## Product origin, asset và baseline Web

Dành một registration Product tại `/vink-service-worker.js`, scope `/`, cùng Product origin. URL entry ổn định trên asset inventory và kiểm update/rollback, không rơi vào HTML fallback của SPA. Lối vào dựa trên hướng standalone của [#504](https://github.com/loveoverflowcom/vink/issues/504); [#204](https://github.com/loveoverflowcom/vink/issues/204) dùng lại registration khi bổ sung offline shell, không tạo cache riêng chứa response phiên/inbox hoặc đăng ký chồng scope. Staff và preview origin không thuộc hợp đồng này. Script và asset rollout thuộc các lát sau.

Trước PR 4, khóa SHA, browser/OS, thiết bị, corpus và điều kiện mạng theo [baseline Web](../../engineering/web-performance-baseline.md). Lấy số byte nén JS/WASM trên đường khởi động và thời gian đến inbox dùng được trên cùng build Product. Tách profile cold (cache rỗng) và warm (cùng release, cache nóng), ghi mẫu p50/p95 và số mẫu, kiểm cả push chưa bật và sau khi đăng ký bằng fake tại lát Web. Ghi dataset, cache state, transport và startup của registration; chốt ngân sách từ baseline thực đo. #937 chưa đo và chưa có kết quả browser, OS hay production.

### Lát Web #940

**CHOICE-01 = binding `web-sys`.** `Notification`, `ServiceWorkerContainer`, `PushManager` và
`PushSubscription` đã có trong `web-sys` 0.3.107. Rust gọi `Notification.requestPermission()`
đồng bộ trong handler của công tắc, trước mọi `await`, nên giữ user activation mà không cần JS
bridge. Chỉ thêm feature `web-sys`; Rust giữ session, scope, command key và điều hướng.
Service Worker là script duy nhất được thêm vào [inventory](../../engineering/web-preview-boundary.md#script-trong-product-web).
Đối chứng gói CSR và cold/warm boot theo [baseline hiệu năng Web](../../engineering/web-performance-baseline.md).

- **Cài đặt trên Web (#1109, chuyển chỗ #1152).** Công tắc duy nhất nằm ở Tài khoản → Cài đặt
  (`/settings`) → nhóm Thông báo, chỉ khi phiên có phạm vi Thông báo. Hộp thư `/notifications`
  (`/thong-bao` chuyển hướng 301) chỉ còn danh sách và không có khối đẩy. Chỉ thao tác bật
  mới được hỏi quyền; vào Cài đặt chỉ đọc trạng thái trình duyệt. Không nhắc khi gửi bài. Xem [LayoutSpec §10](design.md#10-công-tắc-web-push-trên-thiết-bị-940).
  Khi tab hiện lại hoặc nhận focus, cập nhật quyền trình duyệt tại chỗ. Nếu lời nhắc không xuất hiện,
  người dùng có thể cho phép trong cài đặt trang web, kiểm tra lại rồi chủ động bật.
- **Đọc lại.** Nhóm Thông báo trong Cài đặt đọc subscription của browser. Chỉ khi có subscription mới gọi
  `POST config` để đọc binding của phiên hiện tại, nên thiết bị chưa opt-in không gửi request push.
  Đổi phiên hoặc scope đọc lại và bỏ kết quả đang bay. Không lưu endpoint/keys vào Web Storage,
  không dựa vào `pushsubscriptionchange`.
- **Bật.** Từ chối hoặc chưa trả lời prompt không gửi request. Config phải `AVAILABLE`, có VAPID key,
  installation scope và đúng `/vink-service-worker.js` với scope `/`. Subscription cũ của owner khác,
  key khác hoặc grant đã thu hồi bị hủy, rồi tạo subscription mới với `userVisibleOnly`. Không có binding
  active thì `register`; binding active nhưng thiếu subscription của thiết bị thì `update` với generation
  hiện tại. Mất mạng thử lại đúng một lần với cùng command key. Lệnh bị từ chối hủy subscription vừa tạo.
- **Tắt.** Đọc config mới, `revoke` đúng generation (404 coi như đã tắt), rồi hủy subscription.
- **Service Worker.** [Script](../../../apps/vink-web/service-worker/vink-service-worker.js) không có
  `fetch` listener, cache hay request mạng. Mọi push hiện “Vink · Bạn có thông báo mới” với tag `vink-inbox`
  qua `waitUntil(showNotification(...))`, kể cả payload thiếu, lỗi hay khác version. Click đóng thông báo,
  focus tab đang ở `/notifications` cùng origin, nếu không thì mở tab mới tại `/notifications`; các tab khác giữ
  nguyên trang và chữ chưa lưu. Push và click không đánh Seen/Read.
- **Phân phối.** `cargo xtask build bundle` và `build spa` copy script ra gốc site, ngoài namespace
  `pkg/` theo revision. Host SSR phục vụ file qua route riêng với `Cache-Control: no-cache`, vì route
  catch-all của trang sẽ che file gốc site; host chỉ có API không phục vụ script này. Script được tải lại
  qua `updateViaCache: 'none'` và `skipWaiting`. [Inventory production, header và rollback](../../../infra/production/web-push.md)
  dùng cùng URL và scope. #204 dùng lại registration này.
- **Kiểm chứng.** [Unit SW](../../../apps/vink-web/e2e/service-worker.test.mjs) và
  [E2E](../../../apps/vink-web/e2e/web-push-smoke.mjs) trong `verify web --scenario notifications`.
  Phần giả lập gồm lần đóng lời nhắc có kiểm soát, phản hồi Gateway và đối tượng `PushSubscription` (headless Chrome không có push service).
  Phần thật: registration, permission qua CDP, user activation lúc hỏi quyền, push gửi tới worker qua CDP.
  Banner OS, click thật, provider và thiết bị iOS/Android/desktop thuộc #941.

