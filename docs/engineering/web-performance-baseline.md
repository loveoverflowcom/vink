# Web Performance #234 — baseline Khám phá → Reader → Back

**Hiện trạng:** Scenario `perf-baseline` trong catalog `xtask` và harness CDP hiện hữu, chạy
opt-in với App/PostgreSQL scratch thật. Baseline release của khách đã chạy 10 cold + 10 warm.
Lượt debug `997d97d` là lịch sử, khác cả profile và phiên khách, không dùng
làm mốc để tuyên bố tăng tốc. Đây là kiểm thử lab, không phải RUM hay SLA.

## Phương pháp

- `verify web --scenario perf-baseline --release` build App release và bundle `wasm-release` bằng
  planner/executor hiện có. Bỏ `--release` chọn dev, không dùng chung hai profile trong một lượt.
  Full Web không tự chạy scenario này. Rollback phần đo bằng cách bỏ selector.
- App chạy không có LocalFixture principal cho baseline công khai. #100 seed 14 work;
  [fixture #234](../../apps/vink-web/e2e/fixtures/web-perf-journey.sql) thêm 186 work theo document
  v1 (cùng encoding đã đối chiếu ở #229) và 1.000 nhận xét trong một thread (800 gốc + 200 phản
  hồi). PostgreSQL kiểm số đếm. Trình duyệt giữ page size thật, **40 comment nodes** trong lượt
  đã đo; không mount cả corpus. Main kiểm actor/own/capability trong phiên fixture riêng.
- Cold: xóa HTTP cache trước một document mới tại đường tìm kiếm có `q=kiem thu`. OS, PostgreSQL
  và process Chrome vẫn nóng. Warm: liên kết mở hot Reader rồi liên kết trở về đúng scope trên
  cùng document. Control history dựng document thật có Navigation Timing `back_forward`, tắt
  BFCache riêng cho scenario; đừng gộp ca này với Back trong SPA.
- Ledger ghi **intent quan sát được** (điều hướng, refresh, retry, invalidation) và từng
  **transport attempt** theo loại/key ẩn danh. Không suy số logical flight nội bộ từ số GET.
  `validator_sent` dùng thêm request ExtraInfo; `wire_status` có thể là 304 khi browser giao 200.
  Chuỗi redirect giữ từng hop nhưng để wire status/validator chưa xác định nếu ExtraInfo mơ hồ.
  Catalog, actor, own và endorsement tách khỏi Reader/list. Path dữ liệu mẫu, tên tham số và mã
  key là đủ cho đối soát; không ghi giá trị query, header, cookie hoặc body.
- Raw RUM-free: TTFB, thời điểm hàng đầu tiên/hydration, main text Reader, readiness của reload
  thảo luận, bytes tài liệu/bundle (bao gồm raw, `gzip -6`, `brotli q6`, `brotli q11` và SHA-256
  cho `vink.css`, `vink_bg.wasm`, `vink.js`, `vink-editor.js` cùng kích thước SSR HTML thực của
  `discovery_filtered` và `reader_hot` từ #417), long task, layout shift và Event Timing (≥16 ms) khi Chrome
  hỗ trợ. Milestone warm chứa chi phí CDP/poll. DOM/listener counters và V8 heap chỉ là proxy;
  probe release đo owner/timer trực tiếp. RSS và WASM heap attribution có giới hạn ghi ở báo cáo. Báo median/range/p95 lab;
  không dùng p95 với 10 mẫu làm gate, không suy field p75.

~~~sh
./tools/local-budget run -- cargo xtask verify web --scenario perf-baseline --release --plan
cargo xtask verify web --scenario perf-baseline --release
cargo xtask verify web --scenario main --scenario discovery --scenario review --release
node --test apps/vink-web/e2e/web-perf-baseline.test.mjs
~~~

Trên macOS: launcher dùng được cho build, unit và planner. Lane có chạy Chrome dùng lệnh trực
tiếp theo [local-resource-budget](local-resource-budget.md). Runtime cần `VINK_TEST_DATABASE_URL`
đến PostgreSQL scratch thật; đích output là `target/verify-web/<run-id>/`, không có deployed collector.

## Kết quả release ngày 18/11/2026

Năm AC đã được kiểm trên corpus ngắn và corpus 200.000 đoạn. Median click → article khi Reader chưa cache là 43,05 ms ở bài ngắn và 1.240,55 ms ở bài dài trong phép giữ discussion bằng CDP. Phần release hiện đo trực tiếp số owner và timer của READ-02. Chi phí thân hai observer trên lượt cold bài ngắn có median 0,85 ms.

## Tải lại và mở lại trên production (#473)

“Warm” ở trên là điều hướng SPA trong cùng document, không phải reload hay mở lại. Ngày 24/11/2026
đã đo normal reload, mở lại tab, mở lại trình duyệt, Back, hard reload và SPA trên release live
`e9872556`, kèm so sánh với Cantos, phân rã TTFB theo chặng và đối chứng nén cục bộ.

## Khởi tạo WASM khi mở lại (#490)

Lab ngày 29/11/2026 dùng `512f1f858f7a8fbaa71fc033a4ffe7d362a521b4`, `cargo xtask build web
--release` (Rust 1.99.1, wasm-bindgen 0.2.129) và App SSR thật với PostgreSQL 17.12 scratch.
Đo khách tại `/` trên Chrome Headless Shell 158.0.8127.88, V8 15.8.62.31, viewport 390 × 844
DPR 3, CPU CDP 4×, HTTP identity loopback. Các biến thể dùng cùng App và JS, thay đúng
`vink_bg.wasm` sau wasm-bindgen. Mỗi mẫu dùng profile mới, mở trang, đóng tab rồi mở tab mới,
sau đó thoát Chrome bình thường và mở lại Chrome với cùng profile. Proxy fixture phục vụ
WASM với `application/wasm`, ETag theo SHA-256 và `Cache-Control: public, max-age=31536000, immutable`.

| Đầu ra | WASM thô (byte) | Brotli q11 (byte) | Code section (byte) | Thân hàm |
| --- | ---: | ---: | ---: | ---: |
| wasm-bindgen hiện hành | 9.829.538 | 1.934.330 | 8.965.817 | 69.965 |
| Binaryen 133 `-Oz` | 8.434.762 | 2.118.491 | 7.629.036 | 34.040 |
| Binaryen 133 `-O2` | 8.938.032 | 2.118.877 | 8.133.223 | 33.319 |
| Binaryen 133 `--duplicate-function-elimination` | 9.727.515 | 1.920.040 | 8.866.530 | 67.547 |

Brotli q11 đo offline bằng `node:zlib`. Timing dùng bản identity để so sánh cùng đường
khởi tạo. Thời điểm hydrated là lúc quan sát `data-hydrated` trên `<html>`; long task Σ
tính phần giao với khoảng FCP → marker. `instantiateStreaming` đo từ lệnh gọi đến
lúc promise hoàn tất. Chrome ghi cache byte qua CDP riêng với event biên dịch V8.

Các median dưới đây tính bằng ms, trên 6 profile mỗi biến thể, thứ tự lượt chạy đảo
giữa hai block. Cả 36 lượt mở lại dùng byte WASM từ disk cache (`fromDiskCache`, `transferSize=0`).

| Ca | Đầu ra | FCP | Hydrated | Long task Σ | Instantiate streaming |
| --- | --- | ---: | ---: | ---: | ---: |
| Mở lại tab | wasm-bindgen | 192 | 1.007,7 | 791,6 | 182,9 |
| | `-Oz` | 188 | 822,3 | 609,6 | 164,5 |
| | `-O2` | 198 | 959,5 | 645,7 | 143,3 |
| Mở lại trình duyệt | wasm-bindgen | 178 | 876,3 | 637,7 | 195,5 |
| | `-Oz` | 204 | 951,5 | 712,6 | 109,7 |
| | `-O2` | 214 | 925,1 | 518,4 | 127,4 |

Hai trace mỗi biến thể bắt đầu trước navigation. Trước marker, `-O2` giảm số sự kiện
`wasm.CompileLazy` trên main thread từ 6.505 xuống 2.727 ở cả hai ca mở lại. Khi mở lại
trình duyệt, tổng thời gian của các sự kiện này là 342–349 ms ở baseline và 196–265 ms với `-O2`.
Mỗi biến thể có `wasm.SerializeModule` ở hai lượt cold và hai lượt mở lại tab. Không quan sát
được `wasm.Deserialize` trong sáu trace mở lại trình duyệt ở cấu hình mặc định. Tình trạng ghi
và đọc code cache bền vững vẫn chưa xác định. [Tài liệu code cache của V8](https://v8.dev/blog/wasm-code-caching)

Chênh lệch giữa hai block khá lớn. Với `-O2`, median long task Σ giảm khoảng 18–19% khi
gộp mẫu, còn median hydrated khi mở lại trình duyệt tăng 49 ms và bản Brotli q11 tăng 9,5%.
`-Oz` làm long task Σ ở ca mở lại trình duyệt tăng 75 ms. Pass loại hàm trùng có đối chứng
riêng, 4 profile mỗi bên. Hydrated tăng từ 924,1 lên 986,1 ms khi mở lại tab và từ 937,5 lên
1.052,3 ms khi mở lại trình duyệt. Bằng chứng hiện tại phù hợp để ưu tiên đo lại `-O2` trên
Android thật trước khi chọn cấu hình phát hành. [Issue #490](https://github.com/loveoverflowcom/vink/issues/490)

Kiểm lại 10 mẫu mobile của #473 ở release `e9872556`: cộng mọi long task trong lượt tải cho median
604,0 ms khi mở lại tab và 566,5 ms khi mở lại trình duyệt. Cắt từng long task về khoảng FCP →
hydrated như #490 cho 587,7 và 551,8 ms. Hai release, môi trường mạng và CPU khác nhau.
[Fixture và cách tổng hợp #473](https://github.com/loveoverflowcom/vink/tree/85ef64f8e492a90b8e0fb1fac3d1b3e99885670d/docs/development/evidence/web-reload-473)

### Đối chứng trên Mac mini sau #687

Lượt Mac dùng source ứng dụng `676ec90260ec58ff0673f39b3cac642a87af46b8`, macOS 15.6,
Apple M4, Chrome 158.0.8127.89 và PostgreSQL 17.11. Build release một lần với Rust 1.99.1
và wasm-bindgen 0.2.129. Proxy loopback thay riêng WASM bằng đầu ra Binaryen 133 `-O2`.
Khách mở `/`, 390 × 844, DPR 3, CPU CDP 4×. Hai block chạy baseline → O2 rồi O2 → baseline,
hai profile mới mỗi biến thể trong từng block. Trace lấy riêng hai profile mỗi biến thể.
Máy còn Firefox chạy nền. Các median dưới đây chỉ so trong lượt Mac.

| Đầu ra | WASM thô (byte) | Brotli q11 (byte) | Code section (byte) | Thân hàm |
| --- | ---: | ---: | ---: | ---: |
| wasm-bindgen | 10.109.377 | 1.986.874 | 9.237.685 | 71.894 |
| `-O2` | 9.192.412 | 2.184.627 | 8.380.654 | 34.147 |

| Ca | Đầu ra | FCP (ms) | Hydrated (ms) | Long task Σ (ms) | Instantiate streaming (ms) |
| --- | --- | ---: | ---: | ---: | ---: |
| Mở lại tab | wasm-bindgen | 138 | 438,50 | 278,10 | 78,50 |
| | `-O2` | 132 | 354,80 | 196,30 | 40,95 |
| Mở lại trình duyệt | wasm-bindgen | 136 | 417,80 | 262,70 | 73,15 |
| | `-O2` | 134 | 346,15 | 193,05 | 40,05 |

Cả 16 lượt mở lại của ma trận timing lấy byte WASM từ disk cache, transfer bằng 0.
Trước marker, main thread ghi 6.590 lần `wasm.CompileLazy` với baseline và 2.752 lần với
`-O2` trong từng trace mở lại. Cả hai biến thể xuất hiện `v8.wasm.compiledModule` cho
`/pkg/vink_bg.wasm`, `wasm.SerializeModule` và `v8.wasm.cachedModule` khi prime.
Đã bật `disabled-by-default-devtools.timeline`. Bốn trace mở lại Chrome đều ghi streaming,
không ghi `moduleCacheHit`, `moduleCacheInvalid`, `moduleCacheInvalidDigest` hay `wasm.Deserialize`.
CDP báo không tìm thấy histogram `V8.WasmCodeCaching`. Việc metadata đã được ghi bền và lý do
Chrome không dùng lại vẫn chưa xác định.

Trên M4, cả hai block đều giảm long task với `-O2`. Brotli q11 tăng 197.753 byte (10,0%);
ở lab Linux cũ, median hydrated khi mở lại trình duyệt còn tăng. Android thật chưa chạy.
Giữ cấu hình phát hành hiện hành cho tới khi có phép đo cùng điều kiện trên thiết bị đích.
[Phương pháp, phiên bản và bằng chứng PR #674](https://github.com/loveoverflowcom/vink/pull/674)

## Bàn viết sau hydration (#492)

Ngày 29/11/2026 đo build release SSR (`cargo xtask build web --release`) với App và PostgreSQL
scratch, Chrome 158 headless trên Linux. Principal là tác giả mẫu loopback (`VINK_DEV_PRINCIPAL`),
không qua Identity. CDP `Network.emulateNetworkConditions` thêm 180 ms vào mỗi request, gần median
một chặng API từ Việt Nam ở #473. Mỗi ô là median của 10 mẫu. **Chờ riêng** là thời điểm hàng nháp
đầu tiên có trong DOM trừ thời điểm hydrated. Bản trước là develop `9050a219`, bản sau là cùng
source có thay đổi của #492.

| Latency · CPU | Hành trình | Chờ riêng trước → sau (ms) |
| --- | --- | ---: |
| 180 ms · 1× | Tải lại Bàn viết | 571 → 385 |
| 180 ms · 1× | Mở tab mới, cache ấm | 625 → 438 |
| 180 ms · 4× | Tải lại Bàn viết | 618 → 427 |
| 180 ms · 4× | Mở tab mới, cache ấm | 800 → 596 |
| 0 ms · 1× | Tải lại / tab mới | 40 → 31 / 92 → 77 |

Trước thay đổi, mỗi lần mở có ba request nối tiếp sau hydration: `GET /auth/session`,
`/auth/session/account`, rồi `/author/works`. Sau thay đổi còn phiên kèm tài khoản rồi danh sách.
Các mẫu chỉ lệch nhau tối đa 15 ms. Hydrated có ba bậc khoảng 315, 475 và 670 ms theo số lượt
revalidate asset, không phụ thuộc thay đổi. Lượt A/B xen kẽ cùng bậc hydrated cho mốc danh sách
tính từ đầu điều hướng 883 → 702 ms khi tải lại và 1.033 → 845 ms khi mở tab mới. SPA vào Bàn viết
sau khi phiên đã xác nhận chỉ gọi danh sách, 204 → 203 ms.

Chuỗi nối tiếp là yếu tố chi phối, khoảng 3 RTT cộng 30–90 ms CPU. #492 chọn hướng A của
`CHOICE-01`: câu trả lời phiên mang tài khoản từ cùng một lần xác định principal. Không chọn B vì
frontend standalone (#504) không có SSR và B đưa standing riêng vào HTML. Không chọn C vì danh sách
không mang principal, nên client không chặn được nháp của principal khác khi cookie đổi giữa hai
request nếu không thêm contract và prefetch. Danh sách vẫn chờ một RTT sau phiên.

Chạy lại bằng `browser-smoke.mjs --phase desk-startup --base URL --chrome BIN --state FILE` với
App đã đăng nhập. Các tham số tùy chọn là `--latency 180`, `--runs 10` và `--cpu 1`. Mỗi dòng
`DESK_STARTUP` ghi mốc thời gian và path của các API, không ghi query, header, cookie hoặc body.
Chưa đo phiên production, Identity thật, edge và thiết bị thật.

## Nhận xét Markdown (#618)

Corpus Reader gồm 4.000 Unicode scalar tiếng Việt và emoji trong 200 dòng. Đo textarea SSR, thời gian từ nhấn Định dạng đến Comment view, input/caret trên trang tác phẩm và kích thước asset thực từ release. Xem hồ sơ cùng máy trước và sau.
