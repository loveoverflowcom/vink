# Đọc công khai cache-first và lifecycle Web (READ-02)

**Issue:** [#53](https://github.com/loveoverflowcom/vink/issues/53), cập nhật tính đúng tại [#200](https://github.com/loveoverflowcom/vink/issues/200), lifecycle [#202](https://github.com/loveoverflowcom/vink/issues/202), IndexedDB [#203](https://github.com/loveoverflowcom/vink/issues/203), đối soát [#233](https://github.com/loveoverflowcom/vink/issues/233) và ngân sách RAM [#237](https://github.com/loveoverflowcom/vink/issues/237) · **Đối soát hiện hành:** 09/12/2026 (`develop@ce753ba4`)

**Bốn chiều trạng thái (tách biệt độc lập):**
- **Quyết định sản phẩm:** `OPEN` cho chính sách hiển thị dữ liệu cũ (`max_display_age = 15 phút` là giả định kỹ thuật v1, chưa chốt với chủ sản phẩm), `POLICY-02` (clearing khi logout/đổi tài khoản) và UX hết hạn; `VDR-PUBLIC-OFFLINE-AGE@r1` (cửa sổ 24 giờ cho persistence) hiện `current = none`, `head r1 PENDING` (chưa signoff); `PRODUCT_CONFIRMED` cho `O-17@r2` (trang thay thế khi rút bài sau kiểm duyệt; `head r3 PENDING`), `O-03@r2`, `USER-02@r1`, `USER-09@r1` và `PUB-07` (ẩn tác phẩm).
- **Quyết định kiến trúc:** `DESIGN_PROPOSED` cho `READ-01-CHOICE-01..04@r1`, `READ-02-CHOICE-01..04@r1` (chỉ áp dụng ở Web pilot; không tự nâng lên `Accepted` khi test xanh) và `WEB-PERF-07 CHOICE-01 = B`; `VDR-PUBLIC-SNAPSHOT-STORAGE@r1` và `VDR-WEB-READ-LIFECYCLE@r1` hiện `PENDING`. Tương thích với cập nhật CHOICE-01 = A (adapter lỗi có kiểu theo `status + error.code + error.field`) và CHOICE-02 = A (tách `mark_stale` giữ backoff khỏi `mutation_confirmed` wake ngay).
- **Mức triển khai (`implementation level`):** `web` (`apps/vink-web/src/{freshness,public_reads,public_snapshot,public_transport,read_cache,read_lifecycle,contract}.rs`, `pages/{discovery,mod}.rs`): đã có `InMemoryCache::with_budget(READ_CACHE_BUDGET, snapshot_weight_bytes)` (`2 MiB` tổng / `1 MiB` mỗi entry proxy UTF-8 + cấu trúc) và adapter IndexedDB [`public_persistence.rs`](../../../apps/vink-web/src/public_persistence.rs) dưới gate tắt (`ENABLED = false`, `display policy = None`); [Reader CMP](#cmp-và-native) đã có lớp mạng, không lưu cache qua lần mở lại.
- **Bằng chứng kiểm chứng (`verification evidence`):** các bảng ở mục [Bằng chứng](#bằng-chứng), [Lifecycle Web #202](#lifecycle-web-202) và [IndexedDB #203](#indexeddb-203) giữ nguyên SHA, target, môi trường và giới hạn lịch sử của từng lượt chạy; không gán `PASS` lịch sử cho `HEAD`.

Mục tiêu: có snapshot được phép thì hiển thị ngay, làm mới phía sau, không xóa nội dung đang đọc
để hiện loading toàn màn; kiểm tra lại khoảng 2 phút khi màn đang hiển thị. Không thêm cache phía
server, realtime hay Service Worker. Adapter lưu bền #203 nằm dưới gate tắt; xem [IndexedDB](#indexeddb-203).

Giao diện retry và danh sách route Product Web nằm ở
[quy tắc làm mới và phục hồi](../../engineering/product-web-refresh.md).

## Ảnh của bản đăng #1222

Snapshot Reader có thể giữ mã và kích thước ảnh của đúng bản đăng để dành chỗ khi đọc.
App kiểm tra lại quyền của từng URL theo tác phẩm, bản đăng và ảnh trước cả phản hồi có điều kiện.
Ảnh dùng `private, no-store`. Khi tab bị ẩn, Web gỡ ảnh khỏi khung. Khi quay lại, trình duyệt
phải xin lại tệp. Khi thấy con trỏ đổi hoặc URL bị từ chối, Reader bỏ ảnh cũ ngay cả khi
người đọc chưa chọn đổi bản chữ. Tab khách không nhận xác nhận thay đổi của tác giả.
Nếu chưa nhận kết quả mất quyền, tab đó theo nhịp làm mới 120 giây của READ-02 khi đang hiển thị.
Mốc này không trì hoãn việc từ chối yêu cầu ảnh mới ở máy chủ. Xem [WR-08](../writing/editor-images.md#đọc-ảnh-công-khai-1222).

## Intent-prefetch Reader #239

Giữ GET Reader khi người đọc kích hoạt liên kết. Ở bài ngắn, thời gian GET dưới ngưỡng lợi ích 16 ms. Ở bài 200.000 đoạn, body vượt 32 KiB trước khi có cơ chế admission tin cậy.

## Owner và luồng hiện hành

### Luồng và lifetime hiện hành

| Representation / state | Owner và đường đi thật | Lifetime / boundary |
| --- | --- | --- |
| Public SSR | [`works_resource` và `reader_resource`](../../../apps/vink-web/src/public_reads.rs) → [`SharedPublicReads`](../../../apps/vink-web/src/server.rs) → [`PublicReadsAdapter`](../../../services/vink-app/src/http/ssr.rs) → App use case/PostgreSQL | Mỗi SSR request; chỉ public DTO qua hydration, không chuyển service/credential hoặc dùng tab cache trên server |
| Works / typed Reader | [`browser`](../../../apps/vink-web/src/public_reads/browser.rs) ghép [`driver`](../../../apps/vink-web/src/public_reads/driver.rs) với [HTTP](../../../apps/vink-web/src/public_transport.rs) và [`Coordinator`](../../../apps/vink-web/src/public_reads/coordinator.rs) quản lý [`freshness::Store`](../../../apps/vink-web/src/freshness.rs); `Reader` luôn gọi `/reader` | Tab; flight/validation age/removal authority ở Store; `WaiterGuard` và keyed route cleanup giải phóng waiter; snapshot mới không bị seed cũ ghi đè |
| Snapshot retention | [`SnapshotCache`](../../../apps/vink-web/src/read_cache.rs): `InMemoryCache` (ngân sách trọng số [`READ_CACHE_BUDGET`](../../../apps/vink-web/src/public_snapshot.rs): trần `2 MiB` tổng / `1 MiB` mỗi entry proxy) hoặc `NoOpCache`; policy/GC ở `freshness::Store` | Optional retention khác active DTO/flight. Store giữ `max_entries = 16`, `retain_unobserved = 5 phút`; entry đang quan sát giữ active trong `Entry::data` (không đúp bản trong cache), entry vượt trần vẫn đọc/render đủ nhưng không retain; proxy UTF-8 + cấu trúc khác RSS/GPU; eviction không mang authority |
| Timer / lifecycle hints | `public_reads::browser` giữ một scheduler; [`read_events`](../../../apps/vink-web/src/read_events.rs) giữ bộ listeners chung và subscription của view | Public timer dừng khi tab ẩn; mounted no-store owners dùng `WakePolicy`, không timer riêng theo card; cleanup gỡ subscription của view, tab listener tồn tại theo tab |
| Private reads / discussion | [`ReadOwner`](../../../packages/read-lifecycle/src/lib.rs) (dùng chung với Vink Admin, #933), [`PageChain`](../../../apps/vink-web/src/read_lifecycle.rs); public `ViewState` và scoped `OwnState` theo [discussion owner](../discussion/web-reads.md) | Browser private facts có session scope/generation, không SSR/public cache. Public/own/capability là reads có nghĩa riêng, không tính tất cả là duplicate |
| Device snapshot | [`public_persistence`](../../../apps/vink-web/src/public_persistence.rs) → [`indexeddb.js`](../../../apps/vink-web/public-cache/indexeddb.js) dưới coordinator hiện hữu | Adapter đã có, `ENABLED=false`; 32 rows/4 MiB logical UTF-8, envelope ≤512 KiB, queue 8 pending + 1 executing. Không là giới hạn process RAM/GPU; không cold offline launch |
| Chữ/thẻ chưa ACK | [`EditorSession`/`DraftSession`](../../../apps/vink-web/src/desk_state.rs), [`TagSession`](../../../apps/vink-web/src/tag_state.rs), CodeMirror [`BodySource`](../../../apps/vink-web/src/editor.rs) | Feature editor + session scope; tự lưu chữ từ lần gõ đầu, chủ động lưu thẻ, mỗi phần có ticket/version riêng; [save slot #217](../writing/unified-save-design.md) đã merge, không có durable local recovery |
| Comment command / composer | [`DiscussionController`](../../../apps/vink-web/src/discussion_state.rs), `Submission`, typed ACK | Snapshot/key và edit generation bất biến khi gửi; Uncertain dùng exact-key/payload reconcile cùng scope; ACK không xóa chữ mới; collapse khác dispose, không bảo đảm giữ qua rời route/restart |
| Vị trí Khám phá | `remember_public_position` / `restore_public_position` trong [`discovery/return_position.rs`](../../../apps/vink-web/src/pages/discovery/return_position.rs), URL `ExploreContext` | [#236](../discovery/return-position-design.md): đồng bộ row anchor/query/cursor qua router, chờ scope settle và giữ focus người dùng đã chọn; fallback vùng kết quả nếu thiếu hàng. Không có offset snapshot hay retained public view |

### Hiện trạng sau chuỗi `#233`–`#239`

Bảng phân loại backlog tại mốc audit `#233` trước khi làm `#234`–`#239` được lưu ở [snapshot lịch sử `ce753ba4`](https://github.com/loveoverflowcom/vink/blob/ce753ba4f4f04ea4b8f8ac6a3d6e6756403af326/docs/domains/public-reading/read-freshness.md#L39-L49); không đọc lại snapshot đó như việc còn thiếu ngân sách byte RAM hay baseline release.

| Nhóm | Hiện trạng đối chiếu source (`ce753ba4`) và owner |
| --- | --- |
| Đã hoàn tất trong code | `#200/#202`: typed lỗi, backoff/invalidation, Reader shared flight/control, `ReadOwner`/`PageChain`; `#203`: adapter lưu bền [`public_persistence.rs`](../../../apps/vink-web/src/public_persistence.rs) dưới gate `ENABLED = false`; `#217`: save projection; `#234`: harness baseline release opt-in ([Perf baseline](../../engineering/web-performance-baseline.md)); `#235`: giữ SSR `Async` ([SSR Reader](server-rendering.md)); `#236`: return position; `#237`: `InMemoryCache::with_budget(READ_CACHE_BUDGET, snapshot_weight_bytes)` (`2 MiB` tổng / `1 MiB` mỗi entry proxy UTF-8 + cấu trúc) trong [`public_reads.rs`](../../../apps/vink-web/src/public_reads.rs); `#239`: giữ nguyên không intent-prefetch |
| Trùng nếu làm lại | Reader cache framework mới, save-state mới, generic runner mới hoặc document corpus mới; tái sử dụng `#202`, `#217`, `#184` và [#229](https://github.com/loveoverflowcom/vink/issues/229) |
| Còn mở về sản phẩm (`OPEN`/`PENDING`) | `max_display_age = 15 phút` (`OPEN`); [`VDR-PUBLIC-OFFLINE-AGE@r1`](../../decisions/proposals/public-read/VDR-PUBLIC-OFFLINE-AGE.r1.toml) 24 giờ (`PENDING`, chưa signoff); `POLICY-02` clearing khi logout/đổi tài khoản và UX hết hạn (`OPEN`). Giữ `public_persistence::ENABLED = false` và `display policy = None`, không thay policy hoặc bật rollout trong tài liệu này |
| Chưa triển khai / ngoài lab | Top 100 runtime (`NOT_IMPLEMENTED`); thiết bị di động thật, OS IME vật lý, screen-reader hệ điều hành và field RUM chưa đo. Lưu ý `READ_CACHE_BUDGET` chỉ đo proxy UTF-8 + cấu trúc của retention không quan sát, không thay trần RSS OS hay bộ nhớ GPU |

### Query quyết định tại checkout

Kết quả tra `cargo xtask decision query/validate/refs` tại snapshot `44334e5ffd4422f71479780eeb4cc457744ea1c258ea2c3f9e2ee980f6bf02f1` (`205` revisions, `108` declared references, `0` problems; semantic review và signoff là việc riêng). Mốc tra cứu cũ tại `#233` (`develop@6e07806`, `118` revisions, `79` refs) giữ ở [snapshot `ce753ba4`](https://github.com/loveoverflowcom/vink/blob/ce753ba4f4f04ea4b8f8ac6a3d6e6756403af326/docs/domains/public-reading/read-freshness.md#L50-L68).

| IDs | Current / head | Trạng thái / nguồn |
| --- | --- | --- |
| `READ-01-CHOICE-01..04`, `READ-02-CHOICE-01..04`, `DISC-WEB-CHOICE-01..03` | r1 / r1 | `DESIGN_PROPOSED`, [development import](../../decisions/decision-dev-20261112.toml); `source` của từng record giữ commit/path/line nhập |
| `O-17` | r2 / r3 | `current r2` `PRODUCT_CONFIRMED` ([signoff](../../decisions/signoffs/publication/O-17.r2.toml)); `head r3` `PENDING` ([proposal](../../decisions/proposals/publication/O-17.r3.toml)) |
| `O-03` | r2 / r2 | `PRODUCT_CONFIRMED`, [nguồn `af3c34bd`](https://github.com/loveoverflowcom/vink/blob/af3c34bd624be18d404bd5789620759cae0b0ddb/docs/architecture/product-decisions-20261110.md#L187) trong [kho TOML](../../decisions/README.md) |
| `USER-02`, `USER-09` | r1 / r1 | `PRODUCT_CONFIRMED`, [DecisionDelta import](../../decisions/decision-delta-20261110.toml) |
| `D-04`, `D-05` | r1 / r1 | `DESIGN_PROPOSED` (`D-04`), `PROVISIONAL` (`D-05`), [D-log import](../../decisions/decision-log-20261111.toml) |
| `VDR-PUBLIC-OFFLINE-AGE` | none / r1 | `pending_only`, [proposal `PENDING`](../../decisions/proposals/public-read/VDR-PUBLIC-OFFLINE-AGE.r1.toml), SHA-256 `72bb815fc75137819c252cc7cc632a17503389d7bbd0e9fbcf866f3c4900d2aa`; chưa signoff |
| `VDR-PUBLIC-SNAPSHOT-STORAGE` | none / r1 | `pending_only`, [proposal `PENDING`](../../decisions/proposals/platform/VDR-PUBLIC-SNAPSHOT-STORAGE.r1.toml), SHA-256 `c380fad92998d2acb822aad90babad41c5de3b420f8099eaedc3ce7efa038f34`; chưa signoff |
| `VDR-WEB-READ-LIFECYCLE` | none / r1 | `pending_only`, [proposal `PENDING`](../../decisions/proposals/platform/VDR-WEB-READ-LIFECYCLE.r1.toml), SHA-256 `3b5ae7212937087e70b71e4a1bc1d7973e3b26eec22ae8c589feeeff1153e355`; chưa signoff |

### Rule → seam → phép kiểm

| Rule / nguồn thẩm quyền | Seam và assertion hiện hữu | Lệnh để kiểm ở HEAD thực thi / giới hạn |
| --- | --- | --- |
| INV-01/07/08, PUB-05/07, O-17: public visibility và không hồi sinh nội dung | App `reader_work`/HTTP `get_reader`; `public_reads::tests::reader_ticket_orders_cache_refreshes_and_records_request_start`, `reader_ticket_survives_republication_and_private_pointer_invalidation` | `cargo xtask verify unit web --filter public_reads`; Web `main`/`review`/`publication` cho transport/provider thật; unit không chứng minh SQL hoặc DOM |
| READ-02 policy: seed, age, backoff, single-flight | `freshness::tests`, `public_reads::tests`, `cacheFirstPublicReads` trong [browser smoke](../../../apps/vink-web/e2e/browser-smoke.mjs) | Unit web filters `freshness`, `public_reads`; Web `main`. Logical reads, transport attempts và raw/wire304 phải đếm riêng |
| INV-05/08, COM-07/08: private scope và command authority | `read_lifecycle::tests`, `discussion_reads::tests`, `discussion_state`; `discussionSessionRaces` trong [auth smoke](../../../apps/vink-web/e2e/auth-smoke.mjs), `discussionReadingAndWrites` trong [browser smoke](../../../apps/vink-web/e2e/browser-smoke.mjs) | Unit + Web `auth`/`main`; durable receipt/current authority cần PostgreSQL. Mô hình D2T không chứng minh browser/session I/O |
| WR-01/02/05: ACK đúng text và tags | `desk_state::tests::late_acknowledgement_does_not_mark_newer_text_saved`, DraftSession/TagSession, `project_save_slot` | Unit web + Web `main`/`publication`; programmatic composition không là OS IME |
| UX-01/02: main HTML, GET, context | `publicReading`, `cacheFirstPublicReads`, discovery corpus; Async routes trong `lib.rs` | Web `main`/`discovery`/`review`; no-JS/status/privacy khác performance trace hoặc screen-reader |

Các command/scenario trên được đối chiếu với [scoped workflows](../../engineering/scoped-workflows.md) và
`xtask/src/cli.rs`; dùng `--plan` để xem đúng phụ thuộc. Canonical M1/M3/M4 ở `services/vink-app/behavior/publication`
và D2T ở `behavior/discussion` giữ nguyên; [model/replay primitive Web](../../../apps/vink-web/behavior/README.md)
chỉ phủ `ReadOwner/PageChain`, không phủ `freshness::Store/Coordinator`, save reducer hay I/O của Desk.
Mọi bằng chứng lịch sử `#202/#203/#233/#237` bên dưới giữ nguyên SHA và phạm vi của từng lần chạy,
không tự trở thành `PASS` tại `HEAD`.

## HOW

```text
SSR (mỗi request)  Resource → SharedPublicReads in-process      không dùng store; không rò giữa request
Hydrate            Resource lấy dữ liệu hydration ─┐
Điều hướng client  Resource → public_reads::load ──┤
                                                   ▼
          public_reads::browser (owner của tab, apps/vink-web/src/public_reads/browser.rs)
            Coordinator + Store<PublicKey, Snapshot> ─ freshness.rs (policy, ticket, removal fence, GC; không I/O)
            1 timer · listener visibilitychange/focus/online/pageshow · waiter single-flight + WaiterGuard
                                                   ▼
          public_reads::driver → public_transport::fetch_public  cache: no-cache (+ deadline 30 s) + classify_public_read_wire (status + code + field)
            → HTTP cache trình duyệt gửi If-None-Match (ETag READ-01) → 304 được merge thành 200
```

[`PublicPaging`](../../../apps/vink-web/src/pages/discovery/paging.rs) giữ vé tải tiếp hoặc dựng lại cho danh sách đang hiển thị. Khi trang đầu được kiểm lại hoặc phiên đọc đổi, chỉ vé hiện hành được kết thúc lượt bận. Phản hồi cũ không được ghi hàng hay kết thúc lượt thử lại cùng cursor.

View (`PublicResults` trong `pages/discovery/results.rs`, `ReaderLoaded` trong `pages/mod.rs`) render `Live { data,
cached_unverified, refreshing, failed, removed, rejected, key }` và gửi ý định “Thử lại” / “Xem bản mới” / “Thử từ trang đầu” / “Bỏ toàn bộ bộ lọc”.

## Quyết định chọn owner và thư viện (mốc pilot ban đầu)

> **Lưu ý thời điểm:** bảng lựa chọn dưới đây được ghi ở lượt thiết kế pilot ban đầu (Leptos `0.8.22`, toolchain `1.99.1`), không phải cấu hình toolchain tại `HEAD`; phiên bản hiện hành đọc từ `Cargo.toml`/`Cargo.lock`.

Không thêm thư viện mới ở lượt pilot; chỉ thêm `futures-channel 0.3.34` (đã nằm trong dependency graph qua Leptos) và ba feature `web-sys` (`Performance`, `VisibilityState`, `RequestCache`).

| Ứng viên | Kết luận | Lý do |
| --- | --- | --- |
| **Baseline `Resource` mở rộng tối thiểu + owner nhỏ trong app** | **Chọn** | Giữ nguyên SSR/hydration hiện có (Resource vẫn serialize payload); phần mới là một state machine thuần có test đồng hồ giả và một adapter mỏng. Mọi semantics issue đòi (giữ last-success khi lỗi, generation guard, max display age, xóa khi 404, một timer dừng khi ẩn) đều nằm trong code của Vink, đọc và kiểm được. |
| `leptos-fetch 0.4.10` (MIT, MSRV 1.88, Leptos ≥0.8.13) | Chưa chọn; **chưa chạy spike trong Vink** | Đọc source 0.4.10: không có xử lý visibility/focus; mốc stale dùng đồng hồ tường `chrono::Utc::now()`, không monotonic; không có tùy chọn riêng cho `Result::Err` (stale-if-error) hay xóa khi 404; mặc định `stale_time = never`, `gc_time = 5 phút`, interval phải tự cấu hình. Kéo thêm `chrono`, `chrono-humanize`, `codee`, `gloo-timers`, `parking_lot`, `task-local`. Vink vẫn phải viết wrapper cho các điểm trên, nên lợi ích chưa vượt chi phí. Mở lại khi có nhiều query hơn hai endpoint này hoặc cần pagination/subscription của nó. |
| `leptos-use-document-visibility 0.20` / `-window-focus` | Không dùng | `vink-ui` đã có `document_visibility()`; owner cần listener một lần cho cả tab (không theo component), `web_sys` trực tiếp đủ và không thêm feature SSR. |
| Ktor `HttpCache` | Không áp dụng | [Reader CMP](#cmp-và-native) không cài plugin này. |

### Ai giữ validator: phương án A

| Phương án | Kết luận |
| --- | --- |
| **A — Query cache của app + HTTP cache trình duyệt** | **Chọn.** Trình duyệt giữ byte + ETag và tự gửi `If-None-Match`; app không đọc/giữ ETag. Request dùng `cache: "no-cache"`: nếu sau này server đổi header sang có `max-age`, trình duyệt vẫn phải hỏi lại origin trước khi dùng byte đã lưu, nên app không bao giờ ghi `validated_at` cho một bản trình duyệt tự trả từ cache. Không gắn timestamp lên URL; refresh thủ công cũng gửi validator. |
| B — App tự quản validator | Không chọn: phải tự parse 304, đồng bộ data + tag, và tạo owner thứ hai cạnh HTTP cache. Chỉ mở khi A thiếu semantics. |
| C — GET 200 không điều kiện | Đường lui: đổi `RequestCache::NoCache` thành `Reload` trong `public_transport::fetch_public` (hoặc rút ETag phía server theo [READ-01](conditional-reads.md#rút-lại-theo-endpoint)); UI không đổi. |

App không tự gửi validator, nên raw `304` không thể đến tay app. Nếu vẫn đến (proxy lạ, thay đổi
sau này): **không** parse JSON rỗng; gửi đúng **một** request `cache: "reload"` không điều kiện;
`304` lần nữa → lỗi tạm thời (`freshness::public_status`).

## Chính sách v1 (đề xuất, có thể đo/chỉnh)

<!-- vdr: active READ-02-CHOICE-01@r1 -->
<!-- vdr: active READ-02-CHOICE-02@r1 -->
<!-- vdr: active READ-02-CHOICE-03@r1 -->
<!-- vdr: active READ-02-CHOICE-04@r1 -->

Hằng số ở `freshness::Policy::V1`. Mọi mốc thời gian dùng `performance.now()` (monotonic theo tab).

| Tham số / sự kiện | Hành vi |
| --- | --- |
| `stale_after = 120 s` | Ngưỡng kiểm tra lại, **không phải TTL**: không xóa gì. `validated_at` là thời điểm **bắt đầu** request được origin xác nhận (cận dưới, an toàn); đọc cache không gia hạn nó |
| Timer | Một timer cho cả tab, hẹn đến mốc sớm nhất của các key đang được view quan sát: `validated_at + 120 s + spread`, spread ngẫu nhiên `0–15 s` chọn lại sau mỗi lần xác nhận. Không timer theo card |
| Mount, `focus`, hiện lại (`visibilitychange`), `online`, `pageshow` | Kiểm tra nếu đã quá 120 s (không cộng spread). Gộp với request đang chạy (single-flight); bốn tín hiệu đồng thời → một request. `online` chỉ là gợi ý: lỗi vẫn backoff |
| Ẩn tab | Hủy timer, bỏ qua mọi tín hiệu trừ thao tác thủ công; hiện lại thì kiểm tra nếu stale |
| “Thử lại” (thủ công) | `Trigger::Manual` bỏ qua ngưỡng 120 s và backoff, vẫn single-flight và vẫn có validator (`rejected` dừng kiểm tra tự động trừ khi mở điều hướng mới hoặc thử lại có chủ đích) |
| Lỗi `4xx` / từ chối có kiểu (**CHOICE-01 A**) | Adapter có kiểu phân loại theo `status + error.code + error.field` trên hợp đồng hiện có (**không** parse `error.message`; giới hạn envelope 64 KiB). `422 validation_failed cursor` → `RestartCursor` (dừng retry cursor cũ, hiện `#restart-public` về trang 1); `422 validation_failed` theo `q`/`tag`/`limit`/`query` → `InvalidInput` (báo đúng lỗi nhập liệu + link bỏ lọc, không kẹt vòng lặp reset cursor); envelope hỏng/code lạ/`400`/`414` → `Fallback` (dừng retry tự động với thông báo hữu hạn) |
| Lỗi tạm (`429`, mạng, timeout 30 s, `5xx`, raw `304` lần hai) | Giữ last-success trên màn hình với thông báo riêng; backoff 5 → 10 → 20 → 40 → 80 → 120 s (trần), jitter 80–100 %, tôn trọng `Retry-After` dạng giây (trần 120 s). Không retry mutation |
| `404` / rút bài / ẩn bài (`Outcome::Removed`, `invalidate_withdrawn`) | Rút snapshot Published của key `Reader` ngay và ghi **removal fence** (`Store::removed` + `Coordinator::withdrawn`), lọc card khỏi mọi `WorkList` đang giữ hoặc `seed` cũ hơn mốc rút bài, nhận typed control trực tiếp từ `/api/v1/works/{id}/reader` (`ReviewWithdrawn` / `Hidden` theo `O-17@r2` / `PUB-07`). **Không** là tombstone vĩnh viễn: điều hướng `load()` mới nhận `200` (`Outcome::Fresh`) sẽ gỡ fence khi tác phẩm được công khai lại |
| Bản đổi nội dung (`200` khác) | Khám phá cập nhật tại chỗ (key ổn định: giữ row, focus, scroll). Reader **không** thay chữ đang đọc: hiện “Tác phẩm vừa có bản cập nhật” + “Xem bản mới”; áp dụng thì về đầu nội dung và focus `#noi-dung` |
| `max_display_age = 15 phút` | Snapshot xác nhận quá 15 phút không được render ngay ở **lần mount mới** (sẽ tải với loading thật). Nội dung đang trên màn hình không bị rút vì lỗi tạm |
| `retain_unobserved = 5 phút`, `max_entries = 16`, `READ_CACHE_BUDGET = 2 MiB / 1 MiB` proxy | **Retention theo trọng số trong [`InMemoryCache`](../../../apps/vink-web/src/read_cache.rs) + trần `16` entry / `5 phút` không quan sát (`#237`, `WEB-PERF-07 CHOICE-01 = B`)**: `snapshot_weight_bytes` tính proxy UTF-8 + container cấu trúc không cấp phát heap. Sau #255, document giữ một chuỗi source: đếm byte nguyên văn (NFD/CRLF/dòng trống), không cộng allocation cho từng dòng. Entry `> 1 MiB` đọc/hiển thị bình thường khi mở nhưng bỏ qua lưu sau `release`; tổng vượt `2 MiB` thì evict LRU đơn điệu theo thứ tự `put`. Entry đang quan sát không giữ bản đúp trong cache và không bị eviction làm mất chữ |
| Hydration | Snapshot SSR được seed với `validated_at = 0` (chỉ tính cận dưới an toàn của điều hướng hiện tại). Trang mở bằng back/forward có `rendered_at = -∞` vì tuổi HTML cache không rõ. `seed` bị chặn nếu đã có snapshot mới hơn, request đang bay, hoặc removal fence tại/sau `rendered_at` |
| Tách `mark_stale` vs `mutation_confirmed` (**CHOICE-02 A**) | **`mark_stale` / `mark_stale_where`** (stale chung) đánh dấu `stale = true` và vô hiệu hóa ticket đang bay nhưng **giữ nguyên `failures`/`retry_at`** để không vượt backoff khi lỗi tạm; đọc `status()`/`changed()` hay lặp `mark_stale` không xóa backoff. **`mutation_confirmed` / `mutation_confirmed_where`** (qua `invalidate_publication` / `invalidate_withdrawn` từ ACK của `pages/publication.rs` và đường đọc `/reader`) đánh dấu `immediate_retry = true` để các owner **đang quan sát trên tab hiện** kiểm tra lại ngay không cần chờ timer 120 s (gộp single-flight; owner ẩn hoặc không có view quan sát không tự poll). Lưu nháp riêng vẫn **không** invalidate snapshot công khai |

Ngoài phạm vi store: nháp riêng (`no-store`, CAS/409), editor CodeMirror và văn bản chưa lưu,
discussion (`/discussion/public*` dùng `ViewState`, `/discussion/me` dùng `discussion_reads::OwnState`, không cache),
endorsements, catalog thẻ, `vink-worker` outbox và màn Bàn viết/kiểm duyệt. Luồng sản phẩm đang bật vẫn chỉ ở bộ nhớ tab;
đóng tab/kill process là mất. #203 có seam `clear_device_cache()` cho durable clear và dọn RAM,
nhưng chưa có UI hoặc caller reset cache công khai khi đổi tài khoản/phiên. Cache này không chứa
dữ liệu riêng theo tài khoản. Adapter IndexedDB nằm dưới gate tắt; chưa có HTTP disk policy
riêng/Service Worker. Không xem một seam clear là policy logout đã được chốt.

### Chỗ còn cần quyết định sản phẩm

1. **Hiển thị dữ liệu cũ:** v1 chọn hướng 1 của issue — giữ snapshot công khai đã xem trong phiên
   tab, có trạng thái “chưa làm mới được”, revalidate khi online/hiện lại, và `max_display_age`
   15 phút cho lần mount mới. Giá trị 15 phút là giả định `OPEN` cần chủ sản phẩm chốt.
2. **Rút bài đa thiết bị:** tab khác / thiết bị khác vẫn chỉ nhận ra bản bị gỡ ở lần revalidate/mở
   lại tiếp theo (404 / `reader`), trừ khi chính tab đó thực hiện mutation hoặc mở `/works/{id}`.
3. **Offline full-text:** chưa bật. Adapter lưu bền, migration và kiểm thử thuộc [#203](#indexeddb-203);
   proposal 24 giờ đã ghi, còn policy account clearing/thiết bị dùng chung và UX hết hạn trước rollout.

## Ranh giới race và an toàn

- **Ticket tăng đơn điệu** cho mỗi request; chỉ ticket hiện hành của entry được commit.
  `mark_stale`, `mutation_confirmed`, `remove`, `clear` làm request đang chạy không thể commit; ticket
  không bao giờ lặp và kết hợp **removal fence** (`withdrawn` + `removed`) chặn `seed` cũ hơn mốc
  gỡ bài hồi sinh bản đã rút hoặc card đã gỡ. Không so sánh ETag để suy bản mới.
- **Đọc `/reader`:** một key/flight cho Resource và kiểm nền; cả cache và kết quả trả về Resource
  phải qua ticket hiện hành. Invalidation không xóa removal fence. Phản hồi cũ (kể cả `404` hoặc
  trang ẩn) không ghi đè phản hồi mới, kể cả khi đồng hồ có cùng giá trị. `validated_at` lấy lúc
  bắt đầu request; cleanup của keyed route owner hủy waiter và fence flight không còn observer.
- **Single-flight & dọn waiter (`WaiterGuard`):** view mount khi chưa có snapshot hiển thị được sẽ chờ
  request đang chạy (`Load::Join`), không tạo request thứ hai. Nếu view unmount/Future bị drop trước
  khi hoàn tất, `WaiterGuard` hủy đúng `WaiterId`; nếu `invalidate`/`withdraw`/`remove`/`clear` xảy ra
  lúc fetch khởi tạo đang chờ, waiter được khởi động lại ngay (khi còn hợp lệ) hoặc giải quyết ngay
  (`NotFound`/`Unavailable`), không bao giờ treo trạng thái bận/chờ vô hạn.
- **Key** = `PublicKey::Works(ExploreQuery)` gồm **`q`, `tags` chuẩn hóa và `cursor`** (Khám phá #100
  đã bỏ việc chỉ lọc local trong 12 card), hoặc `PublicKey::Reader(work_id)` cho trang đọc. Key và
  đọc công khai của READ-02 **không chứa actor/token/cookie** (công khai hoàn toàn không gọi Identity);
  mọi dữ liệu theo tài khoản như `/discussion/me` dùng vé generation tách biệt ngoài READ-02.
- **SSR:** store chỉ tồn tại trong bundle trình duyệt (`cfg(feature = "hydrate")`); server không có
  cache dùng chung giữa request/người dùng. HTML không-JS, status 404/422/503 và metadata giữ nguyên.
- Listener lifecycle cài một lần cho tab; view chỉ `observe`/`release` khi mount/unmount, nên điều
  hướng lặp lại không cộng dồn listener hay timer.

## Kiểm kê bề mặt đọc công khai, con trỏ, cache và vòng đời

Phân biệt rạch ròi bốn khái niệm dễ nhầm lẫn:
- **Con trỏ phân trang (`DiscoveryCursor` / `PageCursor`) vs sync watermark:** mọi cursor trong Vink là
  keyset cursor gắn chặt với một truy vấn/bộ lọc/ngữ cảnh bất biến (chống trượt trang/đổi phạm vi bằng
  `422 cursor`), **không** phải sync watermark đa thiết bị để đồng bộ delta.
- **Thư mục hữu hạn / top-K (`MAX_PAGE_SIZE = 24`, `MAX_LISTED_TAGS = 200`, `MAX_SUGGESTIONS = 10`) vs
  full-library mirror:** trình duyệt không tải toàn bộ thư viện hay đồng bộ bảng tìm kiếm offline.
- **Soft cap (`16` entry) vs ngân sách byte RAM (#237) vs disk quota (#203):** READ-02 giới hạn đồng thời `max_entries = 16` (`retain_unobserved = 5 phút`) ở `Store` và trọng số logic `READ_CACHE_BUDGET` (`max_total_bytes = 2 MiB`, `max_entry_bytes = 1 MiB` proxy UTF-8 + cấu trúc) ở `InMemoryCache`. Ngưỡng này tách biệt hoàn toàn với disk quota IndexedDB `4 MiB / 512 KiB` (`ENABLED=false`) và **không** bảo đảm trần RSS cấp tiến trình OS hoặc bộ nhớ GPU trình duyệt.
- **Runtime vs model:** **Top 100 (`TOP`)** và ranking/recommendations vẫn chỉ là model đích trong
  `services/vink-app/behavior/target` (`NOT_IMPLEMENTED` trong runtime/UI); **CMP/native** đã có
  model, vòng đời đọc và adapter HTTP cho Reader.

| Endpoint / Owner | Phạm vi actor & cache HTTP (READ-01) | Con trỏ / Giới hạn dữ liệu | Cache client (READ-02) & Key | Vòng đời & Hủy / Rút |
| --- | --- | --- | --- | --- |
| `GET /api/v1/works` | Công khai (`no Actor`); `200`/`304`: `ETag` strong + `private, no-cache`; lỗi `422`/`503`: `no-store` | `DiscoveryCursor` v2 (33 B: `published_at + work_id + SearchScope` SHA-256), **không** là sync watermark; `limit` mặc định `12`, tối đa `24`; tối đa `4` tag lọc (`8` ref) | **Có (Web pilot):** `PublicKey::Works(q, canonical_tags, cursor)`, stale 120 s, `max_display_age` 15 m, soft cap 16 | Card của tác phẩm bị `invalidate_withdrawn` được cắt khỏi snapshot & `seed` cũ hơn mốc rút, rồi xác nhận lại với origin; `422 cursor` → `#restart-public`; `422 q/tag/limit/query` → báo lỗi field, dừng retry |
| `GET /api/v1/works/{work_id}/publication` | Công khai (`no Actor`); `200`/`304`: `ETag` strong + `private, no-cache`; `404`/lỗi: `no-store` | Theo `work_id`, chỉ trỏ `revision_id` đang công khai hiện hành | API còn tồn tại; **không là endpoint của `PublicKey::Reader`** sau #202. `publication_resource` không có page caller tại #233 và đã gỡ ở #1494 | Không trả Hidden/ReviewWithdrawn. Không đồng nhất wire `Publication` với `ReaderResponse`; không dùng API này thay typed control read |
| `GET /api/v1/works/{work_id}/reader` | Công khai (`no Actor`); khi công khai dùng `ETag` READ-01 (`private, no-cache`), khi `ReviewWithdrawn`/`Hidden` (`200`) hoặc `404`/`503` trả `no-store` | Read model đơn `ReaderResponse` (`published` / `review_withdrawn` / `hidden`) | Điều hướng và kiểm trang thay thế dùng ticket `PublicKey::Reader(work_id)`; kết quả công khai cập nhật cache READ-02, trạng thái ẩn/gỡ không cache | Ticket hiện hành mới được trả vào UI hoặc thu hồi snapshot; `ReviewWithdrawn`/`Hidden` hiện notice + bình luận đủ điều kiện (`noindex`, không title/body) |
| `GET /api/v1/tags`, `/tags/suggestions`, `/tags/slugs/{slug}` | Công khai (`no Actor`); `Cache-Control: no-store`, chưa có `ETag` READ-01 | Bounded/top-K catalog: `MAX_LISTED_TAGS = 200` (+ `truncated`), `MAX_SUGGESTIONS = 10` | **Ngoài READ-02:** nạp theo lượt trang/gõ có debounce/hủy từ UI | Đổi/ngừng dùng thẻ phản ánh ngay ở lần gọi kế tiếp |
| `GET /api/v1/works/{work_id}/discussion/public`, `.../roots/{root_id}/replies` | Công khai (`no Actor`); `Cache-Control: no-store`, chưa có `ETag` | `PageCursor` v1 (`created_at ASC, id ASC`, `CursorScope::Thread`), trang mặc định `20`, tối đa `50`, preview `3` reply | **Ngoài READ-02:** không đưa vào `freshness::Store` | `404`/`409` khi tác phẩm gỡ/ẩn hoặc sai phạm vi cursor |
| `GET /api/v1/works/{work_id}/discussion/me` | Có auth (`Actor`, `401` cho khách, `503` khi Identity lỗi); `no-store` | `PageCursor` v1 (`CursorScope::Own`), batch `20` | **Ngoài READ-02:** `discussion_reads::OwnState` (generation-fenced ticket trong RAM, không cache liên phiên) | Tự reset khi `clear` session hoặc đổi tài khoản |
| `GET /api/v1/works/{work_id}/endorsements`, `/endorsements/me` (`PUT .../endorsement/me`) | Tổng hợp công khai (`no Actor`) và trạng thái riêng (`/endorsements/me`, có auth); `no-store` | Tóm tắt theo work/target | **Ngoài READ-02:** controller riêng của LVE; `409 revision_changed` báo READ-02 kiểm tra lại | Đọc riêng không trộn với cache công khai |
| Top 100 (`TOP`) | — | — | **NOT_IMPLEMENTED** (chỉ có model đích trong `services/vink-app/behavior/target`) | Chưa có API hay UI |

## Bằng chứng

> **Phân lớp thời điểm:** các số liệu dưới đây là bằng chứng lịch sử gắn đúng SHA/corpus/profile lúc chạy; giữ nguyên để đối chiếu, không gán kết quả `PASS` lịch sử cho `HEAD`.

### Số đo pilot READ-02 (lịch sử `develop@fab4f95` → READ-02 pilot)

**Môi trường tham chiếu READ-02 pilot trước đó:** Apple M4, macOS 26.5.2, Chrome headless, server
debug của `verify web` trên loopback, dataset seed (1 tác phẩm công khai). Một lần chạy, không lặp
thống kê (không đo lại riêng bộ số microbenchmark và kích thước `wasm-release` ở lần sửa `#200`).

| Đại lượng | Trước (`develop@fab4f95`) | Sau (READ-02 pilot) |
| --- | --- | --- |
| Thời gian từ click tới row khi quay lại Khám phá trong 120 s | Luôn tải lại qua mạng + loading | 6–10 ms, **0 request**, không loading (lần ghé đầu qua mạng: 7–19 ms trên loopback) |
| Request list mỗi lần quay lại Khám phá trong 120 s | 1 | 0 |
| Request khi hiện lại/focus/online/pageshow cùng lúc lúc stale | — (không làm mới) | 1, có `If-None-Match`, wire 304 |
| Request khi tab ẩn | 0 | 0 (timer bị hủy) |
| Request định kỳ khi màn hiển thị | 0 | ≤ 1 mỗi `120–135 s` cho mỗi key đang hiển thị (từ policy; timer thật không được chờ trong smoke) |
| `vink_web.wasm` `wasm-release` trước wasm-bindgen | 12 800 367 B (gzip -9: 2 398 576) | 13 342 443 B (+4,2 %; gzip -9: 2 494 225, +4,0 %) |

Số mili-giây trên loopback chỉ cho thấy đường cache không chờ mạng, không phải latency thực tế.
Không đo bộ nhớ heap; trần mềm là 16 entry × kích thước một publication (cộng entry đang có waiter
hoặc quan sát). Truy vấn phía server cho một 304 không đổi so với READ-01 (vẫn một câu SQL).

### Ngân sách byte RAM trong READ-02 (#237, WEB-PERF-07 / CHOICE-01)

**Bằng chứng lịch sử từ base `origin/develop@afb4020` (18/11/2026).** Resource đang chờ mount và view đang quan sát có lifetime riêng. Hết cả hai owner, Store mới đưa snapshot vào admission. Rút bài chỉ sửa danh sách chứa card và giữ thứ tự eviction của các Reader khác. Gate thiết bị tắt bỏ qua bước dựng envelope. Với source hợp lệ 2 MiB, B giao đủ dữ liệu cho view, rồi refetch khi mở lại.

Bản sửa từ base `origin/develop@afb4020` đo và chọn **`WEB-PERF-07 CHOICE-01 = B`** trên 21 case corpus `#229` + baseline `#234` ở build `release`/`wasm-release`. Lưu ý theo [`public_snapshot.rs`](../../../apps/vink-web/src/public_snapshot.rs): phép đo clone/heap của `#237` thuộc mô hình blocks/lines cũ; từ `#255`, document canonical giữ một chuỗi source UTF-8 duy nhất nên trọng số đếm byte nguyên văn mà không cộng allocation theo từng dòng.

1. **Product decision:** giữ nguyên `OPEN` cho chính sách hiển thị cũ `max_display_age = 15 phút`, `24 giờ` offline và UX dọn cache; `O-17@r2` và `O-03@r2` giữ `PRODUCT_CONFIRMED`.
2. **Architecture decision:** `READ-01/02`, `DISC-WEB` và `WEB-PERF-07 CHOICE-01 = B` ở trạng thái **`DESIGN_PROPOSED`** (bài test xanh và PR không tự nâng lên `Accepted`). Không signoff `VDR-*`, không bật `public_persistence::ENABLED = false`, không đổi 15 phút/24 giờ.
3. **Implementation level:** **`web`** (`apps/vink-web/src/{read_cache,freshness,public_reads}.rs`): `InMemoryCache::with_budget(READ_CACHE_BUDGET, snapshot_weight_bytes)` với `max_total_bytes = 2 MiB` (`2_097_152 B`), `max_entry_bytes = 1 MiB` (`1_048_576 B`), eviction theo thứ tự `put` (entry được đưa vào cache sớm nhất rời trước); `Store::observe` rút bản sao khỏi cache khi đang quan sát, `Store::seed` bỏ clone thừa/xóa cache bị thay, `Store::edit`/`edit_all` trả bản sửa không quan sát về lại `SnapshotCache`, hủy waiter cuối fence ticket cũ trước khi nhận payload. `park_unobserved` là seam riêng; không suy test hủy waiter đã chạy nhánh `Applied::Fresh`. Rollback về `RetentionBudget::UNBOUNDED` ở đối số budget; `NoOpCache` cần đổi cả generic type của `Owner.coord` và initializer, rồi kiểm trên diff rollback.
4. **Verification evidence lịch sử của tác giả:** Các kết quả tác giả khai báo trên cây trước commit: `verify quick` (`PASS`), `vink-web --lib --features ssr` (`240 passed; 0 failed; 1 ignored`), `verify unit web --filter public_reads` (`14 passed; 0 failed; 1 ignored`), đối chứng âm bỏ removal fence (`FAIL` có chủ đích ở negative-control.log rồi `PASS` `1/1`), `decision validate/refs` (`PASS`, `0` problems), và `verify web --scenario main --scenario discovery --scenario review --scenario perf-baseline --scenario return-position --release` (`PASS` cả 5 scenario trên Chrome/PG scratch, ngoài `local-budget` vì browser `UNSUPPORTED`). Corpus/probe A/B/C (`--release`) chạy trước bước inject/khôi phục đối chứng âm trên cùng logic Option B; `storage`, `restart`, `endorsement`, `auth`, `password`, `publication`, `verify discussion/kani/postgres/expressions` và CMP là `NOT_RUN`.
   - **Tách biến & giới hạn:** `snapshot_weight_bytes` chỉ tính proxy UTF-8 + container cấu trúc của snapshot không quan sát; không phải trần RSS OS hay bộ nhớ GPU. `INV-01/07/08`: không đổi rule hay mô hình M1/M3/M4 hoặc D2T; `apps/vink-web/behavior/read-lifecycle.qnt` chỉ phủ `ReadOwner`/`PageChain` nên ranh giới `Store`/`Coordinator` được kiểm bằng production unit conformance, race matrix và đối chứng âm bỏ fence.

## CMP và native

[EPIC #1052](https://github.com/loveoverflowcom/vink/issues/1052) đặt model và
[ReadOwner](../../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/lifecycle/ReadOwner.kt)
ở `:core` Kotlin. Ticket so sánh theo giá trị, phân biệt từng lần mount. Test JVM replay phần
vòng đời đọc một bài của [vector Web](../../../apps/vink-web/behavior/README.md).

Trong `:shared`, [ReaderRuntime](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/runtime/ReaderRuntime.kt)
tuần tự hóa intent và kết quả trên từng màn. Đổi bài hoặc rời màn vô hiệu hóa ticket trước khi hủy
request. Chỉ kết quả hiện hành mới được thay đổi nội dung. Trang thay thế hoặc 404 gỡ cả bản đang
đọc và bản chờ. Lỗi mạng hoặc 5xx có thể giữ bản cùng phạm vi trong RAM.

[ReaderRemote](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/data/remote/ReaderRemote.kt)
gọi GET công khai `/api/v1/works/{work_id}/reader` với `Accept: application/protobuf`, không gửi
validator. Chỉ giải mã 200 đúng MIME. Phản hồi 304 đi vào `Unreadable`, không tự lặp request.
OkHttp (Android và Desktop) và Darwin (iOS) tắt cache và kho cookie. Mở lại màn luôn đọc mới.
OkHttp không giữ kết nối rảnh và không tự gửi lại request. Mỗi lần đọc mở kết nối mới, nên không gặp
kết nối server đã đóng. Darwin tự thay kết nối cũ, nhưng có thể gửi lại GET khi server ngắt sau khi nhận.
Không áp dụng thời hạn cache thử nghiệm của Web.

[Ảnh của bản đang đọc](../writing/editor-images.md#đọc-ảnh-trên-android-và-ios-1224) dùng cùng client. Mỗi lượt có giới hạn 60 giây và
dừng sau 15 giây không có byte. Một ảnh bị từ chối làm Reader đọc lại bài một lần, chung với lượt đang chạy nếu có.

Trên Android #1062 và iOS #1063, host cấp `baseUrl` HTTP(S) tuyệt đối từ cấu hình tin cậy,
không kèm thông tin đăng nhập, query hay fragment. Không lấy host API từ liên kết người dùng.

- Mở lạnh gọi [ReaderLinkEntry.open](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/runtime/ReaderLinkHandler.kt)
  một lần ngoài composition với scope của màn và callback mở Web. Chỉ gắn
  [ReaderRoute](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/ui/reader/ReaderRoute.kt)
  cho kết quả `Native`. Nếu hủy trước khi gắn, gửi `ReaderIntent.Dispose` cho runtime vừa tạo.
- Khi màn đang mở, gọi `runtime.openLink` một lần cho mỗi sự kiện. Nhánh Web đã gọi callback,
  nhánh từ chối giữ nguyên màn. Host xử lý Back hệ thống và truyền `onBack` cho thanh trên.
- Rời màn hoặc thay runtime sẽ giải phóng phiên cũ. Đổi host, mở lại hay khởi động lại tiến trình
  đều cần runtime mới. Desktop chỉ kiểm việc thay phiên và mở lại trong cùng tiến trình.
  App Links và Universal Links thuộc #1126. Kiểm Back, khởi động lại, IME, chữ lớn và trình đọc
  màn hình trên thiết bị thuộc hai host native.

[Smoke với App](../../../apps/vink-mobile/shared/src/desktopTest/kotlin/vink/mobile/shared/ui/reader/ReaderAppSmokeTest.kt)
chỉ chạy khi đặt `VINK_READER_SMOKE_ORIGIN=http://127.0.0.1:<port>` cho
`packages/ui-system/cmp/gradlew -p packages/ui-system/cmp :shared:desktopTest --tests '*ReaderAppSmokeTest' --rerun-tasks`
(tự động bỏ qua khi không đặt biến, từ chối origin ngoài loopback và từ chối seed không khớp trước khi
ghi, in tổng số ca chạy/bỏ qua và tắt cache Gradle khi có biến). Dùng PostgreSQL tạm mới,
`VINK_PROFILE=local`, `VINK_PUBLIC_ORIGIN=http://127.0.0.1:<port>`, `vink-app migrate`, `dev-seed` và
`serve-api` với `VINK_DEV_PRINCIPAL=11111111-1111-4111-8111-111111111111`. Test kiểm đối chứng HTTP
độc lập (`GET /reader` 200 `application/protobuf`, `WorkId`, `revision`, `source`), mở liên kết chuẩn
qua `ReaderLinkEntry.open` và gắn `ReaderRoute` trong `VinkTheme`, kiểm tiêu đề và đoạn thơ trong
semantics trước khi ẩn, chuyển bài mẫu sang riêng tư đúng một lần qua `set-private`, xác nhận HTTP 200
`hidden` kèm `Cache-Control: no-store`, bấm nút **Làm mới** qua semantics của `ReaderRoute` (không gọi
`dispatch` thay nút), kiểm chữ cũ/bản chờ biến mất khỏi UI lẫn cây trợ năng, rồi tháo route và mở lại
cùng URL bằng `ReaderRuntime` mới (chứng minh không giữ cache giữa các lần mở lại màn, không coi là
process death của hệ điều hành thuộc `#1062`/`#1063`). Vì `set-private` đổi trạng thái bài mẫu, mỗi lần
chạy lại phải khởi tạo lại PostgreSQL tạm và chạy `migrate` + `dev-seed` mới.

- Một request cho mỗi owner hiện hành. Đổi bài hay hủy phải chặn phản hồi cũ. Không polling khi ẩn.
- Lỗi tạm có thể giữ bản còn được phép hiển thị với trạng thái lỗi riêng. Control hoặc 404 hiện hành
  gỡ ngay nội dung cũ và bản chờ. Kiểm riêng các ca này ngoài vector vòng đời.
- Khi đánh giá freshness, phân biệt mốc cần kiểm lại, thời gian giữ và tuổi tối đa được hiển thị.
  Đọc không gia hạn, mốc tính từ lúc bắt đầu request. Tham khảo `freshness::tests` và kiểm
  HTTP/lifecycle trên target sản phẩm, tách riêng bằng chứng compile host chẩn đoán.

## Rút lại

- Về GET 200 thường mà vẫn giữ SWR: `RequestCache::Reload` trong `public_transport::fetch_public`.
- Giảm retention sau #202: dùng seam `NoOpCache` và giữ `Coordinator`/`freshness::Store`,
  typed `/reader`, ticket/removal fence cùng lifecycle. Đây là phương án rollback cần kiểm
  conformance và browser trên diff thực tế, không phải công tắc runtime đang có trên UI.
- Không quay lại recipe trước #202 gọi transport trực tiếp từ `publication_resource` rồi
  bỏ owner: cách đó bỏ cả fence đã bảo vệ Resource. Muốn tắt SWR phải review một thay đổi riêng
  ở `works_resource`/`reader_resource`, `PublicResults`/`ReaderLoaded` và kiểm lại quyền đọc.
  #203 đang tắt; nếu rollout sau này đã ghi dữ liệu, rollback còn phải xử lý policy durable clear.

## Chưa làm / rủi ro còn lại

- Đã nối `invalidate_publication` / `invalidate_withdrawn` từ tác giả (`pages/publication.rs`) và áp dụng thu hồi trên đường đọc `/reader` (`public_reads::coordinator::Coordinator::finish` khi `public_reads::reader_resource` nhận `Control`/`404` cho `ReaderLoaded` trong `pages/mod.rs`). Product đã gỡ UI staff (#555). Chưa có caller `clear()` từ `session.rs`/`account`. Rủi ro còn lại là **tab khác hoặc thiết bị khác** chưa nhận push/broadcast liên tab ngay lúc rút bài (vẫn chờ revalidate hoặc lần mở tiếp theo).
- Giá trị giả định `max_display_age = 15 phút` (và chính sách hiển thị stale khi lỗi tạm / offline lâu hơn) vẫn là mục **`OPEN`** chờ chủ sản phẩm chốt; `READ-01-CHOICE-*` và `READ-02-CHOICE-*` vẫn là `DESIGN_PROPOSED`.
- IndexedDB đã có adapter và kiểm thử dưới gate **tắt** ([#203](#indexeddb-203)); offline
  full-text qua restart/App Shell/Service Worker chưa bật, thuộc #204. SQLite và Top 100 runtime vẫn **`NOT_IMPLEMENTED`**.
- Spike `leptos-fetch` chưa chạy trong Vink; kết luận dựa trên tài liệu + source 0.4.10.
- Kiểm trình duyệt chạy trên Chrome headless cục bộ với đồng hồ `performance.now`, `visibilityState` và fault injection Fetch qua CDP; chưa đo trên thiết bị di động thật, mạng chậm hay suspend/resume thật.
- Chưa có Quint model riêng cho `freshness::Store`/`Coordinator`; bằng chứng hành vi là unit + chuỗi ngẫu nhiên có xác định + test coordinator + E2E.

## Lifecycle Web #202

> **Mốc lịch sử:** phần contract dưới đây thuộc lát `#202` trên `develop@ebbde221` (bảng consumer đối soát lại tại `develop@69f71f0` trong `#233`). Proposal kỹ thuật [`VDR-WEB-READ-LIFECYCLE@r1`](../../decisions/proposals/platform/VDR-WEB-READ-LIFECYCLE.r1.toml) hiện `PENDING`; không thay active `READ-02` đã nhập. [Model canonical và replay](../../../apps/vink-web/behavior/README.md) chỉ kiểm `ReadOwner/PageChain`, không kiểm freshness/storage/authority của adapter.

Giữ nguyên trạng thái sản phẩm và kiến trúc ở đầu tài liệu; không chốt retention/offline mới. Mức triển khai là `web`, không có native, Service Worker hay replay mutation trong `#202`. IndexedDB được bổ sung sau đó ở [#203](#indexeddb-203), dưới gate tắt (`ENABLED = false`).

### Contract và lựa chọn kỹ thuật

- **#202 CHOICE-01 A:** `read_lifecycle::{ReadOwner, ReadTicket, PageChain}` là primitive thuần;
  owner giữ DTO, cách gọi transport và authority. `RequestId` duy nhất trong tiến trình/tab,
  scope + generation + input cursor nằm trong ticket. Đổi scope, dispose và supersede append
  làm ticket cũ vô hiệu, kể cả A → B → A hoặc đổi phiên rồi quay về cùng principal.
- **#202 CHOICE-02 A:** key `PublicKey::Reader(work_id)` đọc `/reader` cả lúc mở và refresh.
  Snapshot Published đã được origin xác nhận được giữ trong cửa sổ v1, mở lại không cần chờ
  `/reader` thành công. `CachedUnverified` chỉ là provenance của lần reuse; không cấp quyền.
  Hidden/ReviewWithdrawn là live control fact trong owner, không đưa vào snapshot retention;
  404 là absence, không dùng thay hai control state. Cả ba rút body/title/tags và card ngay;
  ticket/seed cũ không hồi sinh. Publication mới chỉ vào qua response authoritative mới.
- **#202 CHOICE-03 A:** head refresh thành công thay toàn bộ chain, bỏ tail và continuation
  cũ. Trong lúc chờ/lỗi giữ data và cursor đã chấp nhận. Append chỉ cập nhật cursor sau khi
  scope/ticket/input cursor và page hợp lệ; ID overlap/duplicate/cursor cycle bị từ chối,
  không dedup để che thiếu trang. Refresh đang bay gộp signal; refresh thay append đang bay.
- `read_cache::SnapshotCache` chỉ `get/put/remove/clear`; InMemory giữ snapshot không còn
  observer, NoOp bỏ retention. `freshness::Store` giữ active data, validation age, backoff,
  rejection, removal fence và flight bên ngoài cache. Cache lỗi/miss không tạo authority.
- `read_events` có một bộ listener visibility/focus/online/pageshow; subscription riêng chỉ
  tồn tại theo owner đang mount. Public giữ một timer sớm nhất; no-store Desk/discussion chỉ
  nhận lifecycle hints, không thêm timer theo component. `WakePolicy` giữ deadline/backoff;
  reconnect không đọc từ cursor cuối và không replay POST/PUT/DELETE.

### Conformance theo owner

Bảng consumer được đối soát lại tại `69f71f0` trong #233; evidence của #202 ở mục riêng bên dưới
giữ nguyên SHA và phạm vi lần chạy, không bao phủ tự động các consumer merge sau đó.

| Owner thật | Initial / refresh / append / restart | Fence và dữ liệu | Phạm vi tiếp theo |
| --- | --- | --- | --- |
| Discovery (`public_reads::works_resource`, `DiscoveryScope`, `public_reads`) | SSR seed hoặc cache/network; refresh cùng URL page; next/restart bằng link GET có query | Key gồm representation + normalized q/tags/cursor; scope view keyed; Resource waiter hủy theo owner; Store ticket + typed 422 | Không chuyển infinite scroll; limit cố định hiện hành nằm trong endpoint |
| Reader (`ReaderScope`, `ReaderLoaded`) | SSR in-process; browser cache-first `/reader`; refresh giữ bản đang đọc, apply rõ bằng nút | Keyed route owner; một validator cho Memory/NoOp; control no-store thay body; Published đổi chỉ báo bản mới | Không mở rộng cửa sổ 15 phút hoặc giữ full-text qua restart |
| Public discussion (`ViewState`) | SSR public; lifecycle/manual refresh head; roots/replies continuation; refresh bỏ tail | `ReadOwner<Scope>`/`PageChain`, public epoch và mutation guard; stable composers, public DTO | Không cache discussion |
| Own discussion (`OwnState`) | Browser only; head rồi lookup bounded; cursor riêng | Session scope + ticket; page accept trước cursor; lookup thắng listing; 401/403/404 bỏ private facts | Không authority từ public cache |
| Desk list (`DeskIndex`) | Browser only, scoped server query; reconnect head giữ last success, append/đổi phần có giới hạn | `ReadOwner` scope session/query/sort/limit, `AuthorWorkPages` dùng `PageChain`; WakePolicy; route disposal; editor độc lập | [#201](../writing/desk-pagination-implementation.md) sở hữu paging; sau #221/#222 Web đọc `/author/works`, bỏ resume/Recent/1; [owner hiện hành](../writing/author-feedback-implementation.md) |
| Thành viên Staff (`/thanh-vien`, Vink Admin, #933) | Browser only; tìm luôn đổi scope (kể cả cùng truy vấn) rồi head; Tải thêm/Thử lại là append, một read mỗi lúc | Cùng `ReadOwner` với Product, scope là truy vấn đã trim; phiên Staff do adapter so `scope()` và shell remount khi đổi principal; append bỏ hàng trùng thay vì `PageChain`; 401/403 xóa hàng đã tải | Ghế, quyền, reauth, ghế cuối và hàng chờ Kiểm duyệt giữ owner riêng của Admin |
| Moderation (consumer lịch sử #205, gỡ trong #555) | Hai `QueuePanel` work/appeals đã dùng ReadOwner/PageChain: head/append/restart, refresh supersede append và lifecycle wake | Session/dispose fence, authority fingerprint đổi xóa chain; 401/403/404 xóa private facts; detail/command có guard riêng | [#205/#223](../moderation/implementation.md#10-hai-queue-hữu-hạn-205) đã triển khai; case detail/author history không được suy là đã paging |

### Seam cho #201 / #205

Scope phía private chứa representation, query/filter/sort/limit và `Session::scope()`; không
chứa cookie/token. Scope đổi gọi `change_scope`, xóa private list/chain của scope cũ ngay.
Owner dispose gọi `dispose`; cancellation transport chỉ best effort. Ví dụ adapter Bàn viết:

```rust,ignore
let ticket = reads.begin(Intent::Append, chain.next_cursor.clone())?;
let page = api::search_drafts(query, sort, limit, ticket.cursor.as_deref()).await?;
// Kiểm DTO đúng endpoint/scope trước accept_page. Không advance cursor từ lỗi transport.
if reads.accept_page(&ticket, &mut chain,
    page.drafts.iter().map(|d| d.work_id.clone()), page.next_cursor.clone()) {
    // Append: extend rows. Initial/Refresh/Restart: replace rows và bỏ tail cũ.
    if ticket.intent == Intent::Append {
        rows.extend(page.drafts);
    } else {
        rows = page.drafts;
    }
}
reads.finish(&ticket); // chỉ settle đúng request; fail/cancel giữ chain và rows
```

`PageChain::generation` tăng khi head được chấp nhận; `next_cursor` chỉ là cursor của chain
đã chấp nhận. `Intent::Restart` là head request giữ query/filter. UI continuation của #201/#205
phải báo tail đã được tải lại khi refresh head, không nối snapshot cũ với head mới.

### LayoutSpec delta

Giữ Quiet Lavender/shared controls và trang URL của Khám phá. First load có loading thật;
refresh giữ list/article, status riêng; lỗi append cạnh continuation và giữ cursor; restart giữ
filter. Reader cache có nhãn “Đang đọc bản đã tải trước đó.”, lỗi verify có “Thử lại”; chỉ
“Xem bản mới” thay chữ và focus đầu bài. Control Hidden/ReviewWithdrawn giữ replacement hiện có.
Touch/pointer/Enter/Space dùng nút/link native; không gesture/ESC handler mới. Signal nền không
đặt focus, remount editor/composer hoặc ghi đè composition. Reduced motion giữ token hiện hành.
Reference là source regression baseline, `NO_APPROVED_REFERENCE` cho fidelity mới; kiểm riêng
390/1440 × chữ100/200 (root font-size, không browser zoom), keyboard/composition mô phỏng.

## IndexedDB #203

Proposal kiến trúc [VDR-PUBLIC-SNAPSHOT-STORAGE@r1](../../decisions/proposals/platform/VDR-PUBLIC-SNAPSHOT-STORAGE.r1.toml) **PENDING** ghi lại envelope/epoch/quota; độc lập với proposal sản phẩm 24 giờ và không bật gate.

**Phạm vi giao:** [#203](https://github.com/loveoverflowcom/vink/issues/203), một PR vào `develop`,
base `f22815ec387bc02792a3cac44899152ff9f1f031` (đã có #202/#201). Không đổi API server.

- **Sản phẩm:** chủ sản phẩm chọn **24 giờ** và “hết hạn sẽ có tín hiệu riêng để xử lý sau” trong
  chat ngày 15/11/2026; nội dung ghi trong
  [VDR-PUBLIC-OFFLINE-AGE@r1](../../decisions/proposals/public-read/VDR-PUBLIC-OFFLINE-AGE.r1.toml),
  `PENDING`, SHA `72bb815fc75137819c252cc7cc632a17503389d7bbd0e9fbcf866f3c4900d2aa`.
  Chưa có exact-revision signoff; không sửa record READ-02 đã nhập. POLICY-02 logout/account switch
  còn **OPEN**; chủ sản phẩm yêu cầu giữ rollout tắt. Cách xử lý UX khi đang đọc mà hết hạn chưa chốt.
- **Kiến trúc:** CHOICE-01 A và CHOICE-02 A là lựa chọn kỹ thuật trong #203, `DESIGN_PROPOSED`.
  Query tại base giữ READ-02-CHOICE-01..04@r1 và READ-01-CHOICE-02@r1 `DESIGN_PROPOSED`,
  O-17@r2 `PRODUCT_CONFIRMED`; registry snapshot
  `f2f2e49cf0c079e71729722841b8e2f50b5d714dc8a87f209700dd47c0e4c1a8` trước proposal mới.
- **Triển khai:** `web` adapter và seam owner đã có; `public_persistence::ENABLED = false` và
  display policy `None`. App bình thường **không mở/ghi/restore IndexedDB**. Memory pilot hiện hành
  giữ semantics v1; 24 giờ chưa thay ngưỡng 15 phút của memory pilot. CMP/native và cold offline
  launch vẫn `NOT_IMPLEMENTED`; PR 4 không thay PR 5.
- **Bằng chứng:** unit owner/envelope và Chrome IndexedDB được tách ở bảng AC dưới đây; không có
  claim production rollout hoặc offline UI E2E khi gate còn tắt.

### Chủ sở hữu và giao thức

[`public_persistence.rs`](../../../apps/vink-web/src/public_persistence.rs) chỉ xây `Envelope` từ
`Snapshot::Works(WorkList)` hoặc `Snapshot::Publication(Publication)` đã được origin chấp nhận.
`Control(Hidden/ReviewWithdrawn)`, SSR seed, private DTO, auth/capability, discussion, nháp, own,
pending/rejected và moderation không có đường persist. Field envelope đóng, nested DTO được kiểm
roundtrip trong Rust trước khi ghi và khi đọc, gồm các trường lồng nhau. Record tự khai provenance không
chứng thực authority: mọi restore chỉ có thể là `CachedUnverified`.

[`indexeddb.js`](../../../apps/vink-web/public-cache/indexeddb.js) chỉ giữ callback IndexedDB và BroadcastChannel. [Reducer Rust](../../../apps/vink-web/src/public_persistence/state.rs) sở hữu fence, eviction và bounded queue; bridge không fetch,
không quyết retry, không quản ETag. HTTP cache vẫn là owner validator duy nhất. API async
`capture → read/restore/write/current` và `barrier(work | null)` độc lập với seam đồng bộ
`SnapshotCache`; không giả `put()` là lưu bền. `restore` trả `hit`, `expired`, `miss`, `unavailable`;
`expired` không kèm body/cursor. Kiểm lease phân biệt `true` (còn hiệu lực), `false` (barrier/known versionchange),
và `null` (storage không khả dụng): lỗi storage không rút RAM hoặc bỏ response online; restore
không có xác nhận lease thì bị bỏ. Đây là tín hiệu cho consumer UX tương lai, chưa có màn xử lý hết hạn.

`Store::begin_restore/restore` dùng RequestId và hàng rào cùng owner hiện hữu: SSR seed, network
completion, scope invalidation, remove/clear/release thắng restore cũ. Restore không đổi flight,
retry/backoff hoặc gia hạn ngày xác nhận. Barrier storage làm rỗng RAM, giữ số observer và chặn SSR
seed trước barrier. Khi tiếp tục hoặc tải lại, tab kiểm metadata để nhận ra broadcast bị mất.
Bộ đếm barrier của tab phân biệt kết quả kiểm lease đến muộn với lần thu hồi mới.
Hai lần capture có thể khác sequence ngay cả khi cùng epoch. Tuổi snapshot được kiểm
lại sau lần chờ storage cuối cùng. Không có
cam kết rút chữ tức thì ở một tab đang bị suspend hoặc mất broadcast trước khi nó chạy lại/check.

### CHOICE-01 A — envelope đầy đủ cho từng query/page

Một row chứa schema `1`, origin chính xác, policy `public-snapshot-v1`, PublicKey (query, tags,
input cursor hoặc work ID), provenance `origin_response`, wall-clock `validated_at_ms`, và payload
đầy đủ (bao gồm `next_cursor`, filters, tags, revision/document). Không entity store hay reference
rời; xóa/corruption/eviction loại cả trang, không phục hồi cursor thiếu data. Thẻ/body giữ Unicode.
Đổi lại, card và publication có thể lặp giữa trang; hard budget đo trên JSON UTF-8 kể cả wrapper
row, không dùng kích thước engine IndexedDB như một số đo có thể bảo đảm.

### CHOICE-02 A — epoch trong transaction

Database riêng `vink-public-snapshots`, IDB version `2`, stores `meta` + `snapshots`.
Metadata chứa random `incarnation`, `epoch`, `sequence`, high-water wall time. `capture` cấp lease
**trước** request/restore. Mọi operation kiểm lease trong cùng readwrite transaction với dữ liệu:

- `clear` tăng epoch và xóa toàn public snapshots. `purge(work)` cũng tăng epoch, xóa publication
  và **toàn trang** có card của work; giữ các row không liên quan. Epoch toàn cache vô hiệu mọi
  writer/restore trước barrier, tránh ledger tombstone tăng vô hạn. Đánh đổi: request của work
  không liên quan cũng phải lấy lease mới trước lần đọc origin tiếp theo.
- Sequence ngăn response cũ ghi đè row đã được request mới ghi; queue không coalesce ngược một
  ticket mới thành cũ. Database bị browser xóa rồi tạo lại nhận incarnation mới, nên epoch 0
  không khớp ticket epoch 0 trước eviction. Metadata hỏng không được tự reset thành epoch 0.
- Chỉ `transaction.oncomplete` ACK bền (yêu cầu `durability: strict`); abort sau request success,
  quota, exception, timeout không ACK. Engine/browser không hỗ trợ option transaction sẽ fallback.
  Không có chứng minh chống mất điện ở phần cứng.
- BroadcastChannel chỉ là tín hiệu để owner đọc durable metadata. Hai tab không nghe broadcast
  vẫn bị transaction fence chặn write/restore cũ ở boundary tiếp theo. Lỗi durable clear không
  được báo thành công; UI clear tương lai phải xử lý `false`, không hứa đã xóa qua restart.

Quy tắc transaction/upgrade được đối chiếu với
[IndexedDB specification](https://w3c.github.io/IndexedDB/#transaction-lifecycle).

### Giới hạn, tuổi, lỗi và migration

| Trường hợp | Hành vi |
| --- | --- |
| Budget | Tối đa **32 row / 4 MiB logical UTF-8**, mỗi envelope ≤ **512 KiB**; loại row có thời điểm xác nhận cũ nhất, tie-break key. Đây là retention, không phải quyền hiển thị |
| Queue | Tối đa **8 pending + 1 executing**, coalesce cùng key, trần nội dung khoảng 4.5 MiB; overflow trả false, không chặn mạng/editor |
| Tuổi | Thời điểm tường lấy trước origin request; không ghi `performance.now`. Cache read không đổi `validated_at_ms`; tuổi ≥ 24 giờ trả expired khi còn record rồi bỏ toàn row. GC đã bỏ trước đó thì miss |
| Đồng hồ | Timestamp không rõ/future/ngoài safe integer bị từ chối; rollback dưới high-water durable tăng epoch, xóa row và trả miss/failure. Không thể chứng minh tuổi thật nếu clock bị chỉnh mà chưa có high-water hoặc origin xác nhận; restore vẫn unverified và rollout tắt |
| Đang observe | Eviction storage không rút active RAM; freshness owner vẫn quyết lifecycle. Chỉ authoritative removal/clear rút dữ liệu. UX expiry của nội dung đang mở là việc còn lại |
| Open denied/blocked/error | Deadline 1.5 s, không treo; instance ngừng thử open sau failure. Request open tới muộn bị close hoặc abort upgrade, không reset vòng lặp |
| Abort/quota/corruption | Không ACK, RAM/network vẫn dùng owner hiện hữu. Corrupt/không đầy đủ/unknown envelope schema bị bỏ toàn row. Không log payload |
| Version 1 → 2 | Discard migration nguyên tử chỉ stores public `meta`/`snapshots` trong database riêng. Giữ store ngoài hai tên này; không xóa localStorage, CacheStorage, editor hoặc auth storage |
| Upgrade/versionchange | Connection cũ đóng và instance disabled; app schema cũ gặp DB version mới hơn fallback, không downgrade/reset. Upgrade abort giữ schema cũ; blocked open không tự delete database |
| NoOp/Memory | Cùng transition suite, nhưng **không bao giờ ACK durable write**. Runtime RAM là Store hiện hành; adapter lỗi không chuyển quyền/retry sang storage |

### AC và bằng chứng #203

> **Mốc lịch sử (`develop@f22815ec`):** mọi kết quả `PASS` dưới đây thuộc lượt chạy của PR `#203` tại base `f22815ec`; `public_persistence::ENABLED` hiện vẫn `false` và không là bằng chứng bật rollout hay `PASS` ở `HEAD`.

Bộ browser [`public-storage-smoke.mjs`](../../../apps/vink-web/e2e/public-storage-smoke.mjs) chạy cùng
harness và app scratch của `cargo xtask verify web --scenario storage`; cũng nằm trong `main`.
Không chạy hai lần khi chọn cả `main` và `storage`. Fixture toàn bộ tổng hợp, không thu bản thảo.

| AC | Owner/assertion | Kết quả / giới hạn |
| --- | --- | --- |
| AC-01 | Envelope Rust + strict JS; reject nested token/private/control, origin/key mismatch; hydration bình thường không mở IDB | **PASS** unit/contract + Chrome `storage`; chỉ hai public representations, production gate tắt |
| AC-02 | Whole-page transaction; abort thật sau request success giữ data/cursor trước đó và không ACK | **PASS** unit decode + transaction IndexedDB thật; ACK chỉ sau `oncomplete` |
| AC-03 | Chrome quota override thật; injection `IDBFactory.open` ném SecurityError; corruption, blocked/versionchange/eviction | **PASS** Chrome `storage`; denial là API fault injection trong Chrome, không phải cấu hình policy OS; lỗi lease trả unavailable, không thu hồi online snapshot như một barrier |
| AC-04 | Hai tab không BroadcastChannel, A frozen → B purge/clear → A active; old write/restore lease bị từ chối | **PASS** unit owner + Chrome `storage`; chỉ boundary chạy lại, không hứa immediate revocation offline |
| AC-05 | Rust restore vs SSR/network/removal/clear, wall age/rollback; kill Chrome và mở lại cùng profile | **PASS** unit owner/age + Chrome `storage`; giữ nguyên envelope và `validated_at_ms` qua process restart |
| AC-06 | Corpus 40 public envelopes; logical bytes/rows; queue overflow/coalesce; whole-page deletion | **PASS** Chrome `storage`: corpus nhỏ còn **32 row**; corpus lớn còn **18 row / 4.059.846 byte logical UTF-8**, dưới 4 MiB; queue tối đa 8 pending + 1 executing |
| AC-07 | V1→V2 discard; abort upgrade rollback; blocked old connection; V3 làm old app đóng và fallback; sentinel namespace khác giữ nguyên | **PASS** Chrome `storage`; không downgrade/reset DB version mới hoặc xóa storage riêng |
| AC-08 | Proposal 24h/tín hiệu expired đã ghi; POLICY-02 OPEN; ENABLED false, display policy None | **OPEN rollout**; chưa signoff revision, chưa UX expiry/logout |
| AC-09 | Shared transitions Memory/NoOp/IndexedDB tại SHA lịch sử của #203; Rust owner suite Memory/NoOp + browser IDB + build hydrate | **PASS** tại boundary adapter/owner; chưa bật composition persistent offline UI, chưa SW/cold launch |

Không đổi visual/interaction UI; không thêm LayoutSpec hoặc CTA. Bằng chứng main là regression
UI hiện hữu; không coi ảnh source baseline là approved reference. Không chạy GitHub CI.
