# Web Performance #234 — baseline Khám phá → Reader → Back

**Hiện trạng và quy tắc đọc (`ce753ba4`):** đây là trang tổng hợp phương pháp đo lab, các ngưỡng kiểm tự động hiện hành và bằng chứng lịch sử theo từng target/profile/fixture/SHA. **Không gộp các phép đo khác điều kiện thành một "baseline HEAD" chung** và không dùng kết quả `PASS` tại SHA cũ để tuyên bố `PASS` ở `HEAD`.

### Ngân sách và harness hiện hành

- **Ba ceiling kiểm tự động cho CSR standalone split** trong [`xtask/src/web_split_budget.rs`](../../xtask/src/web_split_budget.rs) (đơn vị byte Brotli q11; đây là ngưỡng admission đang thực thi, không phải số đo mới tại `HEAD`):
  - WASM lõi (`vink_bg.wasm`): **1.180.000 B**
  - Khởi động (`vink_bg.wasm` + JS entry + loader + snippets): **1.240.000 B**
  - Toàn bộ WASM (`all WASM` gồm lõi + các module đóng gói theo hành trình): **2.200.000 B**
- **Các harness/lane hiện hữu:**
  - `perf-baseline` ([`web-perf-baseline.mjs`](../../apps/vink-web/e2e/web-perf-baseline.mjs), xuất `interpretation_owner = 'docs/engineering/web-performance-baseline.md'`): opt-in với App/PostgreSQL scratch thật (`10 cold + 10 warm`, bài 1 dòng). Lượt debug `997d97d` là lịch sử, khác profile và phiên khách, không dùng làm mốc so tốc độ.
  - `standalone` ([`web-split-performance.mjs`](../../apps/vink-web/e2e/web-split-performance.mjs)): đối chứng Monolith vs Split với gate p50/p95 (`baseline × 1,10 + 100 ms` và `× 1,15 + 100 ms`).
  - `reader_long_document_budget` ([`document_budget.rs`](../../services/vink-app/tests/postgres/document_budget.rs) + [`document-budget.mjs`](../../apps/vink-web/e2e/document-budget.mjs)): lane opt-in cho Reader nhiều đoạn (`#274`).

## Bản đồ baseline theo target, profile và SHA

| Lát / Mục | Target · Chế độ | Profile · Môi trường | Fixture / Corpus | SHA / Ngày | Trạng thái & cách dùng |
| --- | --- | --- | --- | --- | --- |
| [#234 Khám phá → Reader → Back](#kết-quả-release-ngày-18112026) | `SSR + hydrate` | `release` + `wasm-release`, Chrome CDP `10 cold + 10 warm` | `web-perf-journey.sql` (200 work, 1.000 comment) + corpus 200k đoạn | SHA chính xác của lượt release 18/11/2026: `UNKNOWN` trong tài liệu này (lượt debug `997d97d` là lịch sử) | Baseline lab lịch sử; giữ làm ngữ cảnh `perf-baseline`, không gán `PASS` ở `HEAD` |
| [#473 Reload / mở lại / Back / SPA](#tải-lại-và-mở-lại-trên-production-473) | `SSR + hydrate` (live) | `release` live, mobile n=10 | [Fixture `web-reload-473`](https://github.com/loveoverflowcom/vink/tree/85ef64f8e492a90b8e0fb1fac3d1b3e99885670d/docs/development/evidence/web-reload-473) | `e9872556` · 24/11/2026 | Đối chiếu production lịch sử; khác môi trường mạng/CPU với lab |
| [#901 / #902 / #903 Phân bố WASM & spike](#phân-bố-wasm-theo-route-901) | `CSR standalone` & `Hydrate legacy` | `wasm-release`, Chrome 158 `390×844` `4×` CPU (n=5), Binaryen 133 | Seed `[Mẫu] Mưa trên phố cũ` | `57283516` (`#901`) · lịch sử | Spike scratch lịch sử (macro `#[lazy_route]` sinh `unsafe` và lỗi chunk); không đưa vào Product |
| [#905 / #909 Ngân sách WASM standalone](#ngân-sách-wasm-cho-standalone-905) | `CSR standalone` (Monolith vs Split) | `wasm-release`, Apple M4 macOS, Chrome `390×844` `4×` CPU (n=20) | Loopback PG scratch + `web-split-performance.mjs` | `7a7b67db` (`#909`) | Ngưỡng admission `1.180.000 / 1.240.000 / 2.200.000 B` đang thực thi; số đo `7a7b67db` là mốc hồi quy CSR lịch sử |
| [#490 / #687 Khởi tạo WASM khi mở lại](#khởi-tạo-wasm-khi-mở-lại-490) | `SSR + hydrate` | `release` (`wasm-bindgen` vs Binaryen `-Oz`/`-O2`/DFE), `390×844` `4×` CPU | Chrome mở `/` theo profile (n=6 Linux, n=4 Mac M4) | `512f1f85` (29/11/2026) & `676ec902` ([PR #674](https://github.com/loveoverflowcom/vink/pull/674)) | Lab lịch sử; giữ cấu hình phát hành hiện hành chờ đo Android thật |
| [#492 Bàn viết sau hydration](#bàn-viết-sau-hydration-492) | `SSR + hydrate` | `release`, Chrome 158 Linux, CDP 180 ms RTT, n=10 | Loopback `VINK_DEV_PRINCIPAL` | `9050a219` (trước) vs `+ #492` · 29/11/2026 | Đối chứng A/B lịch sử chọn `CHOICE-01 A` (phiên kèm tài khoản) |
| [#618 Nhận xét Markdown](#nhận-xét-markdown-618) | `SSR + hydrate` | `release` (cấu hình máy chi tiết: `UNKNOWN` trong tài liệu này) | Corpus 4.000 Unicode scalar / 200 dòng | `UNKNOWN` trong tài liệu này (xem hồ sơ `#618`) | Bản tóm tắt phạm vi đo; không chứa số đo độc lập trong tệp này |
| [#274 Reader nhiều đoạn](#reader-nhiều-đoạn-274) | `SSR + hydrate` & SPA | `release` + `wasm-release`, Apple M4 macOS 26.5.2, Chrome 158 | Corpus thường + stress 200k ký tự (`tiny_blocks-200000`, …) | `532354ee` (baseline) vs A1 vs A2 | Mốc đối chứng hiện dùng cho `Candidate A2` (`DefaultDocumentHtml` + `.vk-doc-chunk`) |

Đây là kiểm thử lab và đối chiếu kỹ thuật, không phải RUM hay SLA.

## Chi phí khởi động của Web Push (#940, #941)

Đối chứng ngày 10/12/2026 trên Apple M4, macOS 26.5.2, Chrome Headless 159.0.8154.59,
Rust 1.100.1, wasm-bindgen 0.2.130 và Node 26.12.0. Cả hai gói dùng `build spa --release`,
split CSR, cùng cờ mặc định và Brotli q11. Baseline `89dbf193` là predecessor của #940.
Gói so sánh `0e69ab20` gồm #940, các thay đổi `develop` sau đó và gói edge #941. Chênh lệch đo
cho cả khoảng này.

| Chỉ số | Trước | Sau | Δ |
| --- | ---: | ---: | ---: |
| `vink.js` Brotli q11 | 13.078 B | 13.794 B | +716 B |
| `vink_bg.wasm` Brotli q11 | 1.101.879 B | 1.101.202 B | −677 B |
| Tổng startup JS/WASM, kể cả loader và snippets | 1.119.110 B | 1.119.203 B | +93 B |
| Toàn bộ WASM | 2.000.617 B | 2.023.761 B | +23.144 B |
| Service Worker | Chưa có | 1.928 B gốc / 801 B Brotli q11 | +801 B Brotli q11 |
| Shell cold p50 / p95 lab | 306 / 386 ms | 303 / 330 ms | −3 / −56 ms |
| Shell warm p50 / p95 lab | 95 / 97 ms | 96 / 100 ms | +1 / +3 ms |

Chrome chạy 10 cặp cold/warm cho mỗi gói, viewport 390 × 844, CPU 4×. Cold bắt đầu trong
context mới với HTTP cache trống, warm reload cùng context. Cả hai gọi cùng workerd loopback,
backend để offline và mốc là shell CSR đã mount. Trong mẫu guest không có đăng ký SW hoặc request
Web Push trước opt-in. Cả ba ceiling WASM và ngưỡng timing theo cặp đều đạt. Số đo chưa bao gồm
inbox đã đăng nhập, WAN, thời gian provider chuyển phát hay thiết bị thật.

Đo lại bằng [quy trình stage workerd](edge-frontend-implementation.md#đóng-gói-phát-hành-và-rollback-fe)
và `node apps/vink-web/e2e/browser-smoke.mjs --phase web-push-startup --base "$NEW_ORIGIN" --baseline "$OLD_ORIGIN" --chrome "$CHROME" --state "$SCRATCH/state.json" --capture checks`.
Dùng hai origin loopback khác cổng. Harness ghi `web-push-startup.json` và kiểm cả manifest sáng/tối
cùng registration Product sau phép đo. [Runbook và ngưỡng rollout](../../infra/production/web-push.md)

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

> **Mốc lịch sử (SHA `UNKNOWN` trong tài liệu này):** kết quả lab dưới đây thuộc lượt release ngày 18/11/2026 trên `perf-baseline`, không phải phép đo tại `HEAD`.

Năm AC đã được kiểm trên corpus ngắn và corpus 200.000 đoạn. Median click → article khi Reader chưa cache là 43,05 ms ở bài ngắn và 1.240,55 ms ở bài dài trong phép giữ discussion bằng CDP. Phần release hiện đo trực tiếp số owner và timer của READ-02. Chi phí thân hai observer trên lượt cold bài ngắn có median 0,85 ms.

## Tải lại và mở lại trên production (#473)

“Warm” ở trên là điều hướng SPA trong cùng document, không phải reload hay mở lại. Ngày 24/11/2026
đã đo normal reload, mở lại tab, mở lại trình duyệt, Back, hard reload và SPA trên release live
`e9872556`, kèm so sánh với Cantos, phân rã TTFB theo chặng và đối chứng nén cục bộ.

## Phân bố WASM theo route (#901)

Trên source `57283516536914c98b590c8405db77081b1c81ad`, cả 19 route có view trực tiếp
trong [router](../../apps/vink-web/src/lib.rs). Khi khách mở Khám phá, [entry CSR](../../apps/vink-web/index.html)
yêu cầu một module WASM chứa cả trình soạn thảo. CodeMirror đã có dynamic import ở
[editor bridge](../../apps/vink-web/editor/bridge.js). Đồ thị normal của `vink-web` trên
`wasm32-unknown-unknown` có cùng 200 package cho `csr` và `hydrate`, tính cả proc-macro
tham gia build. Feature được kích hoạt và code liên kết khác nhau.

| Chế độ | Tệp | Byte thô | gzip 6 | Brotli 11 |
| --- | --- | ---: | ---: | ---: |
| CSR standalone | `vink_bg.wasm` | 8.692.570 | 2.336.166 | 1.601.496 |
| CSR standalone | `vink.js` | 112.174 | 15.894 | 12.827 |
| Hydrate legacy | `vink_bg.wasm` | 12.087.919 | 3.436.883 | 2.327.653 |
| Hydrate legacy | `vink.js` | 113.175 | 16.008 | 12.901 |

Số byte trong bảng là kích thước từng tệp sau khi nén offline bằng Node 22.15.0. Rust 1.100.1,
bindgen 0.2.130, profile `wasm-release`, macOS 15.6 trên Apple M4. Baseline lịch sử 1,89 MiB
ở #490 thuộc hydrate trên SHA khác. Để đo lại, chạy `VINK_WASM_SPLIT=0 cargo xtask build spa --release` và
`cargo xtask build web --release` qua local-budget. Sau **mỗi** build, giữ bản
`target/wasm32-unknown-unknown/wasm-release/vink_web.wasm` riêng cho chế độ vừa chạy.
Dùng lại các cờ bindgen của [packager](../../xtask/src/web_assets.rs), bỏ
`--remove-name-section` trong bản phân tích và so SHA-256 của code section với bản phát hành.

WABT 1.0.39 (`wasm-objdump -x -j Code`) đếm 67.896 thân hàm CSR (7.724.612 byte)
và 85.171 thân hàm hydrate (11.010.906 byte). Ở CSR, 6.520 hàm thuộc họ
`core::ptr::drop_glue` chiếm 248.217 byte, 327 hàm thuộc
`reactive_graph::graph::subscriber::untrack_with_diagnostics` chiếm 221.589 byte.
Đây là tổng kích thước thân hàm sau monomorphization. Phần tiết kiệm khi tách route
còn phụ thuộc các hàm mà cả hai module cùng gọi và khả năng nén riêng từng tệp.

| Route và tương tác tại snapshot | Ranh giới cần đo |
| --- | --- |
| `/`, `/the/:slug`, `/tac-pham/:id`, `/bo-suu-tap/:id`, `/:author` | Tải view đang mở. Giữ toàn văn Reader và dữ liệu public. Tìm kiếm, xếp hạng, soạn nhận xét và dialog chỉ khởi tạo theo thao tác khi có lợi. |
| `/:author/nguoi-theo-doi`, `/:author/dang-theo-doi`, `/:author/da-luu`, `/tac-pham/:id/tham/:revision` | Tải danh sách theo route, giữ xử lý scope và quyền của từng loader dữ liệu. |
| `/ban-viet`, `/ban-viet/:id`, `/ban-viet/:id/kiem-duyet`, `/ban-viet/bo-suu-tap` | Ưu tiên đo riêng editor và hành trình xuất bản. Giữ context phiên, văn bản chưa lưu và IME. |
| `/thong-bao`, `/thong-bao/nhan-xet/:id/:version` | Kiểm cả popover trong shell vì dùng chung thân inbox với trang thông báo. |
| `/toi`, `/toi/quyen-rieng-tu`, `/toi/chinh-ho-so`, `/toi/dia-chi` | Ưu tiên đo form và dialog theo intent, giữ phần nhận diện phiên cần cho shell. |

### Khả năng dùng macro Leptos đang pin

`#[lazy_route]` chuyển hàm view sang `#[leptos::lazy]`. Với Leptos 0.8.23,
`wasm_split_macros` 0.2.2 sinh hai khối `unsafe extern "C"`, các thuộc tính
`#[unsafe(no_mangle)]` và `unsafe { LazySplitLoader::new(…) }` trong crate gọi.
Một fixture route trên target WASM biên dịch thành công với `--forbid unsafe_code`.
Kiểm expansion của chính fixture phát hiện các khối trên. [Quy tắc workspace](../../Cargo.toml)
áp dụng cả với mã do macro sinh. Loader mặc định còn gọi `.expect("load callback should succeed")`
khi tải thất bại. PR rollout cần kiểm phục hồi qua lỗi chunk.

Cả tích hợp trực tiếp vào xtask và adapter `cargo-leptos --split` dùng cùng marker của macro.
Việc đổi driver build giữ nguyên mã FFI sinh ở caller. Thử nghiệm entry WASM độc lập là lựa
chọn khác trong CHOICE-01, cần quyết định về chi phí khởi tạo runtime và vòng đời điều hướng.
Xem [spike #902](https://github.com/loveoverflowcom/vink/issues/902) và
[điều kiện triển khai #903](https://github.com/loveoverflowcom/vink/issues/903).

Trong bản CSR scratch, route `/ban-viet/:id` dùng `Lazy<EditorRoute>` với view
`DraftEditor`. CLI `wasm_split_cli_support` 0.2.5 nhận bản liên kết với
`-C link-arg=--emit-relocs` trước bindgen 0.2.130 (`--keep-lld-exports --no-demangle`).
Bỏ name section trên core và chunk. Core còn **1.500.036 byte** Brotli q11, chunk Editor
**181.884 byte**, glue chính **13.027 byte** và glue tải chunk **699 byte**.
Riêng WASM mở Khám phá giảm 101.460 byte (6,34%) so với CSR phát hành. Sau lượt đầu
vào editor, tổng WASM tăng 80.424 byte (5,02%). Các mốc 1,50/1,00/0,50 MiB ở Epic
vẫn là giả thuyết ngân sách. Dùng baseline riêng cho từng entry và tính cả tổng theo hành trình.

Deep link nháp của khách tải chunk rồi hiển thị yêu cầu đăng nhập. Trong đối chứng cùng URL,
Chrome trả 404 đúng request chunk. WASM báo `unreachable`, còn lại shell và thiếu nút thử lại
của route. Với pin hiện hành, kết quả spike dừng ở scratch. Ràng buộc mã sinh và ca phục hồi
cùng phải được giải quyết trước khi dùng loader này trong Product.

Với App và PostgreSQL 17.11 local, seed `[Mẫu] Mưa trên phố cũ` và principal tác giả
fixture, Khám phá → Bàn viết chỉ yêu cầu core. Click mở đúng tác phẩm tải chunk Editor
và `vink-editor.js`. Vùng nhập CodeMirror xuất hiện; quay lại Bàn viết rồi mở lại editor trong
cùng document không phát thêm request cho hai tệp đó.

| Khám phá trên Chrome | Cache | Tiêu đề (ms) | Hàng tác phẩm sẵn sàng p50 / p95 (ms) | Tổng long task (ms) | JS + WASM transfer (byte) |
| --- | --- | ---: | ---: | ---: | ---: |
| CSR monolith | Cold | 3.932 | 4.021 / 4.051 | 139 | 8.813.634 |
| CSR split Editor | Cold | 3.629 | 3.718 / 3.721 | 138 | 8.068.417 |
| SSR + hydrate monolith | Cold | 503 | 5.466 / 5.467 | 199 | 12.209.984 |
| CSR monolith | Reload | 3.640 | 3.694 / 3.697 | 0 | 8.692.870 |
| CSR split Editor | Reload | 3.337 | 3.389 / 3.393 | 0 | 7.945.379 |
| SSR + hydrate monolith | Reload | 73 | 5.015 / 5.020 | 0 | 12.088.219 |

Chrome 158.0.8127.108, 390 × 844, DPR 3, CPU 4×, latency 40 ms, download 20 Mbit/s,
upload 4 Mbit/s, HTTP identity. Mỗi ô có 5 lượt. Thứ tự ba biến thể xoay vòng, cold
dùng browser context mới, reload dùng lại context. Tiêu đề và liên kết đầu tiên được đánh
dấu lúc xuất hiện trong DOM; SSR chờ thêm `data-hydrated` cho mốc sẵn sàng. Long task
là tổng thời gian trước mốc đó. Các cột đơn dùng median. p95 với 5 mẫu chỉ là mẫu lớn nhất.
Resource Timing ghi nhận reload vẫn truyền WASM trên cấu hình này. Brotli ở bảng kích thước
được đo offline. Chưa đo Android thật hoặc mạng production.

Trong đối chứng Binaryen 133, bindgen giữ tên Rust mangled để chọn 2.342 symbol chứa
`5pages4desk`. `wasm-split --no-placeholders --split-funcs=@desk-closure` tạo core
1.572.219 byte và chunk 70.311 byte Brotli q11, so với 1.601.965 byte của monolith
cùng cờ đặt tên. Trên Chrome, khách mở `/` gặp `null function` trước khi thấy Khám phá.
Cùng core và JS đó, nạp chunk với imports `{primary}` trước `mount()` thì xuất hiện
tiêu đề và liên kết tác phẩm. Phép chọn theo tên đã chuyển ít nhất một hàm cần lúc khởi động
sang chunk. Nạp sớm cả hai làm tăng 40.565 byte WASM nén.

Thu hẹp danh sách về 135 hàm có đường dẫn **bắt đầu** bằng `vink_web::pages::desk::`
cho core 1.595.495 byte và chunk 11.674 byte Brotli q11. Chrome mở Khám phá và đọc
bài mẫu mà chỉ tải core. Khi mở trực tiếp URL nháp, Chrome tải thêm chunk trước khi hiện
yêu cầu đăng nhập. Phần giảm ở lượt đầu là 6.470 byte (0,40%), còn tổng khi vào Bàn viết
tăng 5.204 byte. Đây là phép thử điều hướng trực tiếp. Tên symbol có thể đổi khi sửa Rust
hoặc tối ưu liên kết. Phương án này chưa đủ cơ sở để đưa danh sách tên hàm vào build Product.

### Ngân sách WASM cho standalone (#905)

Xtask kiểm trên package staging trước publish, kể cả khi bindgen báo `HIT`. Mỗi closure chỉ
được có module của chính miền đó và chunk dùng chung có trong manifest. Kiểm digest trước khi
đo. Node dùng đúng bộ nén Brotli q11 của packager. Kích thước gốc được tính cho asset không
thu nhỏ khi nén. Không tính CSS, font, API hoặc bản JS CodeMirror tải theo thao tác vào ngân sách khởi động.

| Giới hạn release CSR split | Byte tối đa |
| --- | ---: |
| WASM lõi | 1.180.000 |
| Khởi động gồm WASM lõi, JS entry, loader, toàn bộ snippet của bindgen | 1.240.000 |
| WASM lõi và mọi module có thể tải theo hành trình | 2.200.000 |

Khám phá, Reader và Thẻ là đường đọc trực tiếp nên đi cùng shell trong lõi. Hồ sơ tác giả,
danh sách liên quan và bộ sưu tập công khai tải theo route người đọc mở. Bàn viết, Editor,
quản lý bộ sưu tập, tài khoản, chỉnh hồ sơ/quyền riêng tư và thông báo có các closure riêng.
Cụm Editor tải renderer cùng lúc với đọc nháp theo quyền. Tìm tác giả dùng resource của Khám
phá và chỉ tải phần trình bày theo phạm vi tìm. Điều khiển Xếp hạng tải khi chọn chế độ có cờ
hiệu lực. Chi tiết kiểm duyệt tải khi mở đối tượng. Nút xuất bản đi cùng Editor để giữ thao tác
gửi duyệt và trạng thái lưu. Nhận xét dùng lại cơ chế CodeMirror theo thao tác. Staff Admin và
Preview phát hành bằng gói riêng. [Điểm tách](../../apps/vink-web/src/split_routes.rs)

Đối chứng artifact tại `7a7b67dba97ee041c85f2b5075b00e7633b05b1a` sau tích hợp #909.
Cùng macOS Apple M4, Rust 1.100.1 và bindgen 0.2.130, cùng cấu hình release và dữ liệu
build. Cột all-WASM tính tất cả module một lần. CodeMirror có ngân sách riêng.

| Byte Brotli q11 | Monolith | Split | Chênh lệch |
| --- | ---: | ---: | ---: |
| WASM lõi | 1.624.174 | 1.110.930 | −31,60% |
| JS + WASM khởi động | 1.639.452 | 1.128.188 | −31,19% |
| Toàn bộ WASM | 1.624.174 | 2.031.553 | +25,08% |

Từ lõi, nhóm Bàn viết thêm 149.341 B, Editor thêm 238.539 B, hồ sơ tác giả thêm 194.841 B,
Thông báo thêm 43.544 B và bộ sưu tập công khai thêm 18.901 B ở lượt đầu. Các số đã gồm
chunk dùng chung của từng nhóm. Khi một hành trình đi qua nhiều nhóm, trình duyệt tải mỗi
chunk dùng chung một lần trong document.

```sh
cargo xtask build spa --release
VINK_WASM_SPLIT=0 cargo xtask build spa --release
VINK_STANDALONE_PERF_PAIR=1 cargo xtask verify web --scenario standalone --release --capture checks
```

Kịch bản browser dùng hai origin loopback của cùng fixture PostgreSQL và API. Baseline đặt
monolith ở site scratch riêng. Mỗi cặp đảo thứ tự, chạy ở viewport 390×844, 40 ms latency,
20 Mbit/s nhận và 4 Mbit/s gửi qua CDP. Mỗi biến thể có 5 mẫu ở CPU 1× và 20 ở 4× cho
từng trạng thái cold, reload, reopen. Cold dùng context mới, reload và reopen dùng cache của
context đó. Mốc văn bản là heading Khám phá có nội dung trong DOM. Mốc sẵn sàng là khi có
liên kết tác phẩm. Đây là mốc DOM và readiness của fixture. Gate so p50 tối đa baseline
× 1,10 + 100 ms và p95 tối đa baseline × 1,15 + 100 ms. Ghi tổng long task đến readiness,
byte từ Resource Timing và thời gian từ click đến hồ sơ tác giả ở lượt đầu và lượt lặp.
Raw ledger ở `target/verify-web/<run-id>/standalone/wasm-split-performance.json`.
[Đối chứng và gate](../../apps/vink-web/e2e/web-split-performance.mjs)

Lượt Chrome đối chứng `7a7b67db` có 150 quan sát Khám phá và 100 lượt vào hồ sơ tác giả.
Host Node loopback phục vụ identity encoding. Kích thước Brotli ở bảng trên được đo offline.
Bảng dưới dùng CPU 4×, n=20 mỗi biến thể và trạng thái, đơn vị ms. Mỗi ô ghi p50 / p95.

| Mốc | Monolith | Split |
| --- | ---: | ---: |
| Heading Khám phá, cold | 3.947 / 3.955 | 2.618 / 2.623 |
| Sẵn sàng Khám phá, cold | 4.044 / 4.052 | 2.715 / 2.721 |
| Sẵn sàng Khám phá, reload | 3.718 / 3.721 | 190 / 196 |
| Sẵn sàng Khám phá, reopen | 3.852 / 3.859 | 378 / 389 |
| Long task đến sẵn sàng, cold | 139 / 141 | 137 / 139 |
| Bấm từ Reader đến hồ sơ, lần đầu | 156 / 163 | 565 / 574 |
| Bấm từ Reader đến hồ sơ, lặp lại | 134 / 146 | 136 / 146 |

Trong lab, Chrome truyền lại khoảng 8,78 MB mã monolith qua reload và reopen, trong khi
các tệp split lấy từ cache. Không ngoại suy chênh lệch warm sang cache CDN hoặc thiết bị
khác. Lần đầu bấm hồ sơ tốn thêm khoảng 409 ms ở CPU 4× trong cấu hình này, phần đánh đổi
để giảm chi phí cho mọi khách mở Khám phá và Reader. Lượt lặp dùng lại closure trong
document. Chọn split mặc định cho build CSR release theo gate của đường đọc, giữ monolith
làm fallback. Android thật, OS IME và tốc độ production chưa được đo trong lượt này.

Reader giữ cùng nội dung và tương tác. Kiểm legacy bằng Chrome bật và tắt JS ở lát #903
cho cùng SHA-256 văn bản, cùng title và giữ node đoạn đầu sau hydration. Đối chứng lịch sử
#274 cung cấp số byte và chi phí CPU giữa vòng lặp hydrate từng đoạn, static subtree và
containment. CSR tiếp tục dùng shell tĩnh cùng API công khai, còn HTML của legacy mang toàn
văn cho deep link và no-JS. Trì hoãn Product Islands vì thêm yêu cầu sinh HTML theo route.
[Đối chứng #274](#reader-nhiều-đoạn-274) · [Ranh giới #504](../architecture/edge-frontend.md)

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

> **Provenance:** SHA, cấu hình máy và bảng số đo trước/sau của lượt `#618` là `UNKNOWN` trong tệp này; đối chiếu hồ sơ PR/issue `#618` khi cần sử dụng làm mốc so sánh.

Corpus Reader gồm 4.000 Unicode scalar tiếng Việt và emoji trong 200 dòng. Đo textarea SSR, thời gian từ nhấn Định dạng đến Comment view, input/caret trên trang tác phẩm và kích thước asset thực từ release. Xem hồ sơ cùng máy trước và sau.

## Reader nhiều đoạn (#274)

Scenario `perf-baseline` ở trên chỉ seed bài một dòng từ `web-perf-journey.sql`, nên không bao phủ bài có nhiều đoạn. Lane opt-in `reader_long_document_budget` trong [document_budget.rs](../../services/vink-app/tests/postgres/document_budget.rs) cùng phase `reader-document-budget` ở [document-budget.mjs](../../apps/vink-web/e2e/document-budget.mjs) đo bản release (`vink-app` release + `vink-web` `wasm-release`, khách ẩn danh không fixture principal, PostgreSQL scratch thật, HTTP loopback không nén) trên corpus đại diện (`ordinary_poem` 20 khổ, `ordinary_essay` 80 đoạn, `ordinary_long_story` 400 đoạn, `ordinary_markdown`), `boundary_probe` (320 đoạn có thụt lề thơ, NFC/NFD, emoji ZWJ, ký tự HTML) và các ca stress 200.000 ký tự gồm `tiny_blocks-200000` (200.000 đoạn một ký tự), `tiny_blocks-50000`, `poem_tabs-200000`, `vi_nfd-200000`, `emoji-200000` và `escaping-200000`.

**Phương án đã chọn (Candidate A2):** giữ toàn văn SSR và 100% DOM văn bản, không dùng virtualization. Nhánh `Default` tại [document.rs](../../apps/vink-web/src/document.rs) render qua `DefaultDocumentHtml` (`InnerHtmlValue` có escape `&`, `<`, `>`): SSR ghi thẳng thẻ `<p>` không chèn marker hydrate `<!>` cho từng đoạn; hydration (`FROM_SERVER = true`) bỏ duyệt từng nút `<p>` và chỉ giữ `(Element, (len, sha256))` cho cập nhật revision tường minh; SPA/CSR gọi `set_inner_html` một lần. Bài `≤ 200` đoạn giữ nguyên `<p class="vk-block">` phẳng; bài `> 200` đoạn gom mỗi 100 đoạn vào `<div class="vk-doc-chunk">` với thẻ `<p>` gọn và áp `@media screen { .vk-doc-chunk { content-visibility: auto; contain-intrinsic-block-size: auto 320rem; } }` tại [vink.css](../../apps/vink-web/style/vink.css) (`@media print` đặt `content-visibility: visible`). Nhánh Markdown của [#264](https://github.com/loveoverflowcom/vink/issues/264) và layout thường của `#root-list` ở [#238](../domains/discussion/web-reads.md#layout-danh-sách-nhận-xét-238) không thay đổi.

**Môi trường và lấy mẫu:** Apple M4 arm64, 16 GiB RAM, macOS 26.5.2 (Darwin 25.5.0), Rust 1.100.1, wasm-bindgen 0.2.130, Node v26.12.0, PostgreSQL 17.11, Google Chrome `158.0.8127.108` (`--headless=new`, V8 `15.8.62.84`). Lấy median của 5 mẫu HTTP SSR, 5 mẫu cold desktop `1440×900` (xóa HTTP cache), 5 mẫu warm reload, 3 mẫu lab viewport hẹp `390×844` + 4× CDP CPU và 5 chu kỳ SPA lặp Khám phá ↔ Reader (`HeapProfiler.collectGarbage` sau mỗi vòng). Baseline đo trên `develop@532354ee` chưa sửa Reader; A1 chỉ bỏ chi phí hydrate/HTML; A2 thêm `.vk-doc-chunk` + `content-visibility: auto`.

| Chỉ số `tiny_blocks-200000` (median release) | Baseline (`532354ee`) | A1 (chỉ HTML/hydrate) | A2 (A1 + chunk containment) | Ngân sách chốt |
| --- | ---: | ---: | ---: | ---: |
| HTTP SSR (ms) | 97,5 | 37,9 | **38,7** (-60,3%) | `≤ 150 ms` |
| SSR HTML thô (byte) | 6.427.474 | 3.027.471 | **3.091.471** (-51,9%) | `≤ 3,0 MiB` |
| SSR HTML `gzip -6` / `brotli q11` (KiB) | 380,0 / 293,5 | 339,7 / 262,4 | **346,0 / 266,3** | `≤ 600 KiB` |
| Cold desktop FCP / Ready wall (ms) | 232 / 3.044 | 316 / 2.638 | **120 / 387** (-87,3%) | `≤ 1.000 ms` |
| Cold desktop Hydration sau response (ms) | 2.292 | 2.175 | **296** (-87,1%) | `≤ 350 ms` |
| Cold desktop Long tasks tổng (ms) | 1.042 | 942 | **127** (-87,8%) | `≤ 500 ms` |
| Cold desktop Layout + RecalcStyle (ms) | 424 + 514 | 415 + 505 | **5,6 + 52,4** (-93,8%) | `≤ 250 ms` |
| Warm reload Ready / Hydration / LT (ms) | 3.090 / 1.970 / 1.075 | 2.857 / 2.000 / 846 | **378 / 281 / 72** | — |
| Warm SPA Click→Article / Settle / Return (ms) | 826 / 2.037 / 1.110 | 588 / 1.731 / 985 | **107 / 158 / 89** (-92,2%) | `≤ 800 ms` |
| Layout probe: chữ 200% / resize 1440→390 (ms) | 1.392 / 1.756 | 1.376 / 1.554 | **49,7 / 103,2** | `≤ 250 ms` |
| V8 heap / WASM linear / Chrome tree RSS (MiB) | 18,7 / 31,1 / 2.430 | 5,1 / 7,6 / 2.320 | **6,3 / 7,6 / 1.155** | Phẳng sau 5 vòng |
| Mobile `390×844` · 4× CPU: FCP / Hyd / Wall (ms) | 756 / 7.998 / 11.406 | 252 / 6.462 / 8.509 | **156 / 3.996 / 4.398** (-61,4%) | Lab sensitivity |

Corpus thường (`ordinary_poem`, `ordinary_essay`, `ordinary_long_story`, `ordinary_markdown`) không hồi quy SSR, byte, FCP, hydration, long task hay số nút DOM (`≤ 200` đoạn giữ nguyên số nút và selector `.vk-block`); 5 vòng SPA lặp trả số nút DOM và bộ nhớ về mức phẳng; `vink_bg.wasm` giảm 2.838 byte thô (-1.850 byte Brotli q11) và `vink.css` tăng 250 byte thô (+5 byte Brotli q11). Tất cả 19 kiểm tra chức năng đọc (SHA-256 toàn văn, chọn/sao chép xuyên chunk, `window.find`, in PDF, fragment `#feedback-region`/`#muc-2`, nhịp dọc `delta = 0 px`, bàn phím, AX tree, `history.back()`, ma trận 40 ô `320–1440 px` sáng/tối `100%/200%` và SSR tắt JS) đều đạt.

**Giới hạn phép đo, fallback và rollback:**
- Trace Blink trên Chrome 158 xác nhận phần trễ còn lại ở `cold_mobile_4x` (`Layout 1.131 ms + RecalcStyle 1.097 ms`) đến từ tiến trình nền `AIPageContentAgent::ContentBuilder::Build` của Chrome tạm mở khóa display-lock sau `Document::FinishedParsing` (~320–500 ms sau parse; trên 1× CPU chạy khoảng 370 ms ở hậu cảnh rồi khóa lại nên `resize_390` chỉ còn 3,4 ms layout). Hai ca một đoạn 200.000 ký tự (`vi_nfd-200000`, `emoji-200000`) bị giới hạn bởi HarfBuzz shaping trong một `<p>` duy nhất và vẫn cải thiện nhẹ so với baseline.
- Chưa đo trên điện thoại Android/iOS thật, Safari/WebKit, Firefox/Gecko, screen reader hệ điều hành, zoom trình duyệt thật và mạng production/CDN.
- **Fallback:** trình duyệt không hỗ trợ `content-visibility: auto` tự quay về layout luồng chuẩn trong khi vẫn giữ lợi ích A1 (SSR/HTML/hydration/WASM) và toàn văn không cần JS.
- **Rollback:** gỡ khối `@media screen { .vk-doc-chunk { … } }` trong `apps/vink-web/style/vink.css` để tắt containment độc lập, hoặc revert nhánh `Default` trong `apps/vink-web/src/document.rs` về vòng lặp `<p class="vk-block">` của `paragraphs()` mà không ảnh hưởng API, schema, cache hay dữ liệu lưu. [Issue #274](https://github.com/loveoverflowcom/vink/issues/274)

~~~sh
# Chạy tại gốc checkout, dùng cluster PostgreSQL scratch và Chrome của host.
cargo xtask build web --release
DATABASE_URL="${VINK_TEST_DATABASE_URL:?}" VINK_CHROME="${VINK_CHROME:?}" \
  VINK_READER_BUDGET_OUTPUT="$PWD/target/reader-budget-release" \
  cargo test --locked --release -p vink-app --test postgres document_budget::reader_long_document_budget -- --ignored --exact --nocapture
~~~
