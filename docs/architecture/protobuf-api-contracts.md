# ADR: Hợp đồng API Protobuf, thương lượng nội dung HTTP và vận chuyển RPC nội bộ

- **Chiều kiến trúc:** `DESIGN_PROPOSED` (`CHOICE-01` về Private RPC giữ nguyên `PROVISIONAL`; chưa `Accepted`, chưa gán VDR ID — xem [Bốn chiều trạng thái](../README.md#bốn-chiều-trạng-thái)). Việc các PR triển khai đã merge không tự nâng ADR thành `Accepted`.
- **Chiều triển khai (dẫn từ owner sinh tự động):**
  - Toàn bộ kiểm kê operation, bề mặt và trạng thái wire hiện hành nằm tại [Danh mục Protobuf](../api/protobuf-inventory.md) (sinh tự động từ [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml) bằng `cargo xtask api-reference`; không sửa tay).
  - Các đợt đã triển khai trên `develop`: PR 01–06 của Epic [#884](https://github.com/loveoverflowcom/vink/issues/884) (`#886`, `#887`/`#896`, `#888`/`#897`, `#889`/`#898`, `#909`, `#911`) cùng Web Push (`#943`/`#954`) đã hoàn tất schema `.proto`, mã sinh scoped và cấu hình `protobuf_dual` / `protobuf_default` trên bốn bề mặt (`product`, `staff`, [hợp đồng Identity](../../services/vink-identity/contracts/rpc/v1/README.md), [hợp đồng Notifications](../../services/vink-notifications/contracts/rpc/v1/README.md)); các probe `/health/*` giữ HTTP text/JSON tối giản. Công tắc mặc định toàn cục HTTP Product/Staff thuộc PR 07 (`#892`).
- **Tương thích JSON và `legacy-ssr` (giữ nguyên):**
  - Đàm phán `Accept` / `Content-Type` song song `application/json` và `application/protobuf` (mặc định JSON khi thiếu `Accept`); công tắc rollback tức thì bằng `VINK_IDENTITY_RPC_CODEC=json`, `VINK_NOTIFICATIONS_RPC_CODEC=json` và `<meta name="vink-api-codec" content="json">`.
  - Các route HTML SSR và feature `legacy-ssr` nằm ngoài hợp đồng Protobuf nghiệp vụ và không bị thay bởi ADR này.
- **Mốc nền khởi điểm trước chuyển đổi:** nhánh `develop` tại SHA `4e73bb193cc97848b4359ab6644cadcd26d1ef42` (`baseline_total = 207`).

---

## 1. Bối cảnh và mục tiêu

Hệ thống API của Vink xuất phát từ mốc nền **207 thao tác** tại `4e73bb19`; tổng số và phân bổ theo 4 bề mặt (`product`, `staff`, `identity-rpc`, `notifications-rpc`) ở thời điểm hiện tại do [catalog.toml](../../services/vink-app/contracts/http/v1/catalog.toml) và [Danh mục Protobuf](../api/protobuf-inventory.md) sở hữu.

Việc chuyển dần từ JSON sang Protobuf trên các thao tác nghiệp vụ nhằm đạt 4 mục tiêu kỹ thuật có thể đo lường:

1. **Một nguồn chân lý (`catalog.toml` + `.proto`)**: gắn chặt mọi `operation_id` vào bề mặt, nhà cung cấp, caller, nhóm PR, trạng thái di chuyển và ràng buộc `max_request_bytes` / `cacheable`, sinh mã dùng chung theo đúng ranh giới giữa provider (`vink-app`, `vink-identity`, `vink-notifications`) và consumer (`vink-app`, `vink-web`, `vink-admin-web`).
2. **Bảo toàn ngữ nghĩa domain ở tầng dây dẫn**: không đánh mất phân biệt giữa trường bỏ trống (trả `422`), trường xoá rõ ràng (`clear`), và giá trị mặc định trong proto3; bảo toàn `Origin`, phiên, `command_id`, kiểm soát phiên bản/thứ tự kỳ vọng và nguyên tắc không rò rỉ dữ liệu riêng tư qua HTTP cache hay `304 Not Modified`.
3. **Di chuyển an toàn từng phần (zero-downtime rolling rollout)**: hỗ trợ đàm phán `Accept` / `Content-Type` song song JSON và Protobuf, `Vary: Accept`, `ETag` riêng theo biểu diễn, và công tắc rollback tức thời phía trình duyệt trước khi gửi request.
4. **Hạn chế phình chuỗi phụ thuộc & WASM**: giữ compiler/generator nằm hoàn toàn trong `xtask`, chỉ thêm runtime `prost` gọn nhẹ vào các service và Web CSR liên quan (`vink-app`, `vink-identity`, `vink-notifications`, `vink-web`, `vink-admin-web`).

---

## 2. Quy ước Schema `.proto` và Wire Format

| Chủ đề | Quy ước bắt buộc | Lý do kỹ thuật & ví dụ |
| --- | --- | --- |
| **Package & phiên bản** | `vink.<surface>.<domain>.v1` (ví dụ `vink.product.common.v1`, `vink.product.follow.v1`, `vink.staff.*`, `vink.identity.rpc.v1`, `vink.notifications.*`; xem đầy đủ ở [Danh mục Protobuf](../api/protobuf-inventory.md)) | Tách bề mặt (`product`, `staff`, `identity`, `notifications`) và cho phép nâng `v2` độc lập khi cần phá vỡ tương thích. |
| **Hiện diện tường minh (`optional`)** | Bắt buộc dùng từ khoá `optional` của proto3 cho các trường đầu vào bắt buộc ở cấp domain (vd `SetFollowRequest.command_id`, `expected_order`, `following`) và trường tuỳ chọn có thể vắng mặt (`count`, `next_cursor`, `avatar`). | Ngăn bẫy mặc định im lặng của proto3 (`false` / `0` / `""`): khi client gửi thiếu `following` hoặc `expected_order`, server phân biệt được `None` để trả `422 validation_failed` khớp hoàn toàn với JSON `deny_unknown_fields`. |
| **Xoá giá trị tường minh (explicit clear)** | Không dùng giá trị rỗng mặc định hay vắng trường để suy diễn “giữ nguyên” hay “xoá”. Dùng `oneof` hoặc trường/thao tác xoá tách biệt (clear/keep). | Tránh nhầm lẫn giữa patch một phần (`None` = giữ nguyên) với lệnh xoá (`clear = true` hoặc nhánh `oneof Clear`). |
| **Kiểu tổng (`oneof`)** | Biểu diễn tagged union (như `PublicRelationshipListResponse` với `Page` / `Alias` / `Restart`) bằng `oneof kind`. | Không cho phép tồn tại trạng thái lai nửa `page` nửa `alias`; hợp lệ một nhánh tại compile-time và decode fail-closed nếu thiếu nhánh `kind`. |
| **Bảo lưu khi bỏ trường (`reserved`)** | Khi bỏ hoặc đổi tên trường/giá trị enum đã phát hành, **bắt buộc** giữ `reserved <number>;` và `reserved "<name>";` cả hai (cộng tên nếu đổi). | Ngăn tái sử dụng wire tag dẫn đến sai lệch dữ liệu giữa bản client/server cũ và mới. Guard `xtask proto breaking` kiểm tự động dựa trên [wire-baseline.json](../../services/vink-app/contracts/http/v1/proto/wire-baseline.json). |
| **Đơn vị thời gian** | Không dùng tên mơ hồ kiểu `created_at: int64`. Bắt buộc gắn đơn vị rõ ở tên trường (`*_ms`, `*_epoch_ms`, `*_seconds`) hoặc chuỗi RFC 3339 (`*_rfc3339`) tùy hợp đồng hiện hành. | Tránh lệch giây vs mili-giây giữa Rust server, PostgreSQL và WASM client. |
| **Xử lý trường/enum lạ** | Enum luôn đặt `<ENUM>_UNSPECIFIED = 0`. Lệnh ghi / request discriminator gặp giá trị lạ hoặc `UNSPECIFIED` **phải từ chối (fail-closed `422`)**. Response đọc: trường không nhận diện bị bỏ qua để tương thích tiến khi additive, nhưng thiếu nhánh `oneof` bắt buộc hoặc sai `Content-Type` sẽ fail-closed. | Đảm bảo client cũ không hiểu nhầm biến thể quan trọng mới, đồng thời không rơi lặng lẽ sang JSON khi byte thành công bị hỏng. |
| **Giới hạn kích thước & chi phí** | Khai báo `max_request_bytes` trên từng `operation_id` ghi trong `catalog.toml` (ví dụ `product.follow.set_follow = 4096`). Server kiểm trước và trong lúc đọc body (`413 Payload Too Large`); Web từ chối sớm trước khi gửi. | Chặn payload lớn gây áp lực bộ nhớ hoặc varint dài bất thường trước khi vào logic nghiệp vụ. |

Xem schema mẫu tại [common.proto](../../services/vink-app/contracts/http/v1/proto/vink/product/common/v1/common.proto) và [follow.proto](../../services/vink-app/contracts/http/v1/proto/vink/product/follow/v1/follow.proto).

---

## 3. Quy ước thương lượng nội dung HTTP & Cache

Triển khai chuẩn hóa tại [services/vink-app/src/http/wire.rs](../../services/vink-app/src/http/wire.rs), [conditional.rs](../../services/vink-app/src/http/conditional.rs) và [apps/vink-web/src/contract/wire.rs](../../apps/vink-web/src/contract/wire.rs):

1. **`Accept` & ưu tiên codec:** Hỗ trợ `application/protobuf`, `application/json`, `*/*` với q-value (`q=0.0..1.0`) và mức độ cụ thể (exact media type thắng `*/*`, q-value bằng nhau ưu tiên Protobuf trên endpoint dual). Thiếu `Accept` mặc định `application/json` để giữ tương thích tuyệt đối với caller cũ; `Accept` không chấp nhận được trả **`406 Not Acceptable`**.
2. **`Content-Type` đầu vào:** Mọi thao tác nhận body chấp nhận `application/json` hoặc `application/protobuf` (từ chối header `Content-Type` lặp hoặc lạ bằng **`415 Unsupported Media Type`**). Tham số `;charset=...` hay phụ trợ không làm sai nhận diện essence, nhưng body phải giải mã đúng codec khai báo (`400`/`422` khi byte hỏng). **Ngoại lệ cho tệp:** dữ liệu nhị phân lớn đi bằng body thô có giới hạn, sau một lệnh Protobuf giữ chỗ. `catalog.toml` khai báo `raw_request_types` thay cho `proto_request`, bắt buộc có `max_request_bytes`. Phản hồi và lỗi vẫn thương lượng codec như mọi thao tác. Lý do và số đo ở [WR-08](../domains/writing/editor-images.md#tiếp-nhận-tại-app-1215).
3. **`Vary: Accept` & `ETag` theo biểu diễn:** Mọi phản hồi từ endpoint thương lượng nội dung đều gắn `Vary: Accept`. `ETag` được băm từ cả media type chuẩn lẫn byte dây dẫn của biểu diễn đó (`SHA-256(media_type || 0x00 || body)`), nên `If-None-Match` khớp của JSON sẽ **không** trả `304` cho request đòi `application/protobuf` (và ngược lại).
4. **Thứ tự rào quyền trước cache và decode:** Kiểm tra `Origin`, xác thực phiên, và quyền đọc danh sách công khai **trước** `If-None-Match` (`304`) và **trước** bước giải mã body. Tài khoản đặt danh sách riêng tư (`relationship_list_private`) luôn nhận `403` ngay cả khi client gửi `ETag` cũ trước đó.

---

## 4. Lựa chọn bộ công cụ sinh mã và guard tĩnh

| Thành phần | Lựa chọn | Phương án loại bỏ & lý do |
| --- | --- | --- |
| Parser & descriptor `.proto` | **`protox 0.10.0`** (pure Rust, chỉ phụ thuộc ở `xtask`) | Không cần cài binary `protoc` hay `buf` ngoài OS; tránh lệch phiên bản giữa macOS local và CI Linux. |
| Sinh mã Rust struct/enum | **`prost 0.14.6` + `prost-build 0.14.6`** | Kích thước WASM gọn (chỉ thêm `prost` và `prost-derive` vào `vink-web` CSR), không cần heap/reflection thừa như một số runtime khác; mã sinh deterministic. |
| Lint & Breaking guard | **`xtask proto {generate, check, lint, breaking, snapshot-baseline}`** ([xtask/src/protobuf.rs](../../xtask/src/protobuf.rs)) | Không phụ thuộc dịch vụ ngoài; đối chiếu trực tiếp `FileDescriptorSet` từ `protox` với [wire-baseline.json](../../services/vink-app/contracts/http/v1/proto/wire-baseline.json) để chặn đổi tag, đổi kiểu không tương thích, xoá tên chưa `reserved`, hoặc quên đồng bộ `operations.rs` giữa `vink-app` và `vink-web`. |
| Phủ 100% thao tác | **`catalog.toml` + `protobuf-baseline-allowlist.toml`** | Mọi thao tác mới ngoài danh sách nền 207 op bắt buộc phải khai báo nhóm PR, schema `.proto` hoặc lý do non-business cụ thể ngay từ tĩnh check (`cargo xtask verify static api`). |

---

## 5. `CHOICE-01` (`PROVISIONAL`): Vận chuyển Private RPC (Identity & Notifications)

> [!IMPORTANT]
> `CHOICE-01` tiếp tục giữ trạng thái **`PROVISIONAL`** (đã triển khai qua PR 02 / `#896` với công tắc rollback JSON `VINK_IDENTITY_RPC_CODEC=json`, `VINK_NOTIFICATIONS_RPC_CODEC=json`, chưa phải `Accepted`). Sẽ rà soát lại khi có thay đổi topology mạng hoặc nhu cầu streaming/ghép kênh mới.

- **Đề xuất:** Giữ **HTTP/1.1 + `application/protobuf` chạy trên Unix domain socket** sẵn có (kèm xác thực ngang hàng `SO_PEERCRED` / `peer_cred()` theo UID tiến trình và deadline cứng cho từng RPC), thay vì đưa **Tonic / HTTP/2 gRPC** vào stack ngay lúc này.
- **Lý do dựa trên dữ liệu đo đạc tại `vink-app`:**
  - Giao tiếp nội bộ trên cùng máy/node qua Unix domain socket không cần ghép kênh HTTP/2 phức tạp như qua mạng WAN; `HTTP/1.1 + keep-alive + application/protobuf` tận dụng lại trực tiếp `axum` / `hyper` + `wire.rs` đang có.
  - Đo micro-benchmark thật trên Unix domain socket (`services/vink-app/tests/proto_baseline.rs`, `measure_unix_socket_rpc_choice_01`, `N = 200` lần sau warm-up 200 lần, bản `--release`):
    - HTTP/1.1 JSON trên UDS: `p50 = 17 µs`, `p95 = 58 µs`, `p99 = 100 µs`
    - HTTP/1.1 Protobuf trên UDS: `p50 = 17 µs`, `p95 = 58 µs`, `p99 = 108 µs`
  - Loại bỏ hàng chục crate HTTP/2 / `tonic` / `tower` khỏi đồ thị phụ thuộc bình thường của cả `vink-app`, `vink-identity`, `vink-notifications`.
- **Điều kiện xem xét lại (chuyển sang Tonic/HTTP2 nếu cần ở tương lai):** khi tách `vink-identity` hoặc `vink-notifications` qua mạng TCP nhiều hop cần streaming hai chiều thực sự hoặc ghép kênh nhiều luồng song song trên một kết nối duy nhất mà pool HTTP/1.1 trên socket không đáp ứng.

---

## 6. Số liệu nền lịch sử (mốc PR 01) và tiêu chí lên mặc định (PR 07 · #892)

### 6.1. Mốc đo lịch sử kích thước WASM release & cây phụ thuộc (`develop@4e73bb19` vs PR 01)

> [!NOTE]
> Bảng dưới đây là **mốc đo lịch sử của PR 01 (`#886`) tại `develop@4e73bb19`**, không phải kích thước bundle tại HEAD (`vink-admin` trong mốc này sau đã đổi tên thành `vink-admin-web` ở `#931`/`#935`, và các PR 02–06 đã hợp nhất sau đó). Nhiệm vụ hiệu năng Web tổng thể **#801** ở thời điểm lập ADR giữ nguyên trạng thái chưa gán ước lượng.

| Hạng mục đo | Baseline `develop@4e73bb19` | Sau PR 01 (`feat/886-protobuf-toolchain-follow-pilot`) | Chênh lệch |
| --- | --- | --- | --- |
| `vink_bg.wasm` (`raw` / `gzip-6` / `brotli-11`) | `11,862,526 B` / `3,350,106 B` / `2,285,917 B` (`sha256_16=bee6498fffebc1b2`) | `11,889,477 B` / `3,359,919 B` / `2,296,333 B` (`sha256_16=a69ace5f96633cba`) | `+26,951 B` raw / `+9,813 B` gz6 / **`+10,416 B` (`+10.2 KiB`) br11** (trong ngưỡng `<= +30 KiB`) |
| `vink.js` (`raw` / `gzip-6` / `brotli-11`) | `112,504 B` / `16,002 B` / `12,827 B` (`6e6f11d1c2321c1b`) | `113,175 B` / `16,130 B` / `12,916 B` (`1108affae1e937d4`) | `+671 B` raw / `+128 B` gz6 / `+89 B` br11 |
| `vink.css` (`raw` / `gzip-6` / `brotli-11`) | `274,113 B` / `42,980 B` / `34,339 B` (`81d40269d4d83e7e`) | `274,113 B` / `42,980 B` / `34,339 B` (`81d40269d4d83e7e`) | `0 B` |
| Normal crates (`vink-web` WASM CSR) | `258` | `260` | `+2` (`prost`, `prost-derive`) |
| Normal crates (`vink-admin` WASM CSR) | `242` | `242` | `0` |
| Normal crates (`vink-app`) | `418` | `421` | `+3` |
| Normal crates (`xtask`) | `208` | `241` | `+33` (`protox`, `prost-build`, `prost-types` cô lập trong `xtask`) |

### 6.2. Micro-benchmark JSON vs Protobuf (`cargo test --locked --release -p vink-app --test proto_baseline -- --ignored --nocapture`)

| Tải mẫu / phép đo | JSON | Protobuf | Chênh lệch & đơn vị |
| --- | --- | --- | --- |
| Danh sách 20 người theo dõi tiếng Việt (`followers_20_vn`) | `2,564 B` raw / `398 B` gz6 / `300 B` br11 | `1,855 B` raw / `321 B` gz6 / `255 B` br11 | `-27.7%` raw / `-19.3%` gz6 / `-15.0%` br11 |
| Phản hồi ghi theo dõi (`set_follow_resp`) | `201 B` raw / `154 B` gz6 / `119 B` br11 | `53 B` raw / `66 B` gz6 / `57 B` br11 | `-73.6%` raw / `-57.1%` gz6 / `-52.1%` br11 |
| Lỗi `version_conflict` (`conflict_error`) | `199 B` raw | `80 B` raw | `-59.8%` raw |
| Encode 20 mục (`CPU enc_20`, `N=2,000`, `--release`) | `p50=1,708` / `p95=1,750` / `p99=3,250 ns` | `p50=1,584` / `p95=1,708` / `p99=2,000 ns` | `-7.3%` p50, `-38.5%` p99 (`ns/op`) |
| Decode 20 mục (`CPU dec_20`, `N=2,000`, `--release`) | `p50=3,208` / `p95=3,292` / `p99=3,375 ns` | `p50=2,542` / `p95=2,791` / `p99=4,917 ns` | `-20.8%` p50 (`ns/op`) |

### 6.3. Ngưỡng nghiệm thu để bật mặc định toàn cục ở PR 07 (#892)

Để PR 07 bật Protobuf làm mặc định cho toàn bộ thao tác nghiệp vụ, mọi điều kiện sau phải cùng đạt:

1. **Độ phủ 100% thao tác nghiệp vụ:** Không còn `pending_migration` trong `catalog.toml` (trừ các `non_business_*` và alias đã ghi lộ trình gỡ). Mọi thao tác đều có `.pb` golden fixture, regression vector và test `proptest`/PG parity.
2. **Ngân sách WASM (`brotli-11`):** Toàn bộ mã `.proto` sau cả 7 PR không làm `vink_bg.wasm` (Brotli level 11) vượt ngân sách cho phép tính trên nền `4e73bb19` (giữ mức tăng tối đa từng PR hợp lý; cụ thể mọi PR không kéo `prost-reflect`/`protoc`/serde reflection vào bundle).
3. **Tính tương thích 4 chiều (Compatibility Matrix) và `legacy-ssr`:** Server mới phục vụ tốt client JSON cũ, client Protobuf mới làm việc với server mới, client mới nhận được JSON từ server chưa nâng cấp (rollback giữa rolling rollout), công tắc `<meta name="vink-api-codec" content="json|protobuf">` ép được `json` trước khi gửi mà không cần build lại bundle, và các đường HTML SSR / `legacy-ssr` giữ nguyên hoạt động ngoài hợp đồng Protobuf.
4. **Hiệu năng thực tế:** Dung lượng wire nén (`br11` / `gz6`) trên các payload danh sách đọc nhiều (Feed, Discovery, Reader, Comments) giảm tối thiểu 10% so với JSON hoặc cải thiện CPU `p50` decode trên WASM/Server, không gây hồi quy thời gian tải đầu trang hay E2E ổn định.

---

## 7. Tài liệu liên quan

- [Hướng dẫn kỹ thuật Protobuf cho dịch vụ và Web](../engineering/protobuf-guide.md)
- [Thiết kế và kiểm chứng API Vink](../engineering/api-engineering.md)
- [Danh mục thao tác Protobuf (sinh tự động)](../api/protobuf-inventory.md)
- [Hợp đồng HTTP Social Graph (thí điểm Theo dõi #294)](../../services/vink-app/contracts/http/v1/social-graph.md#theo-dõi-tác-giả-và-danh-sách-quan-hệ-294)
