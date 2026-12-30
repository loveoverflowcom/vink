# Web Performance #234 — baseline Khám phá → Reader → Back

## Bản đồ baseline theo target, profile và SHA

Tách SSR + hydrate, CSR split, Preview và production. So cùng host, phiên, fixture,
profile, cờ build và cách nén. Báo SHA, trạng thái cây, máy, phiên bản toolchain,
Chrome, cache, viewport và số mẫu. Kết quả lab không thay thế RUM, SLA hay thiết bị thật.

| Câu hỏi | Phép đo | Ranh giới |
| --- | --- | --- |
| Tổng tải sau thay đổi CSS | [Hành trình #234](#hành-trình-khám-phá-và-reader) | SSR release, khách, App và PostgreSQL scratch |
| CSR có vượt trần | [Ngân sách #905](#ngân-sách-wasm-cho-standalone-905) | Startup và tổng module của một revision |
| Bản đang phục vụ có vượt trần | [Ngân sách #490](#ngân-sách-khởi-động-cho-bản-ssr--hydrate-490) | Gói hydrate release của một revision |
| Chi phí đăng ký thông báo | [Web Push](#chi-phí-khởi-động-của-web-push-940-941) | Shell khách trước opt-in |
| Mở nháp riêng | [Bàn viết](#bàn-viết-sau-hydration-492) | Phiên đã đăng nhập |
| Bài nhiều đoạn | [Reader](#reader-nhiều-đoạn-274) | Corpus riêng, có trường hợp 200.000 đoạn |

## Hành trình Khám phá và Reader

Dùng [catalog và setup](scoped-workflows.md#scenario-web-và-setup) với Chrome, App và
`VINK_TEST_DATABASE_URL` trỏ vào PostgreSQL scratch. Trên macOS, [local-budget](local-resource-budget.md)
quản lý build, unit và plan. Browser qua launcher trả `UNSUPPORTED`. Dùng các lệnh sau trên host hỗ trợ.

```sh
cargo xtask verify web --scenario perf-baseline --release
node --test apps/vink-web/e2e/web-perf-baseline.test.mjs
```

- [Harness](../../apps/vink-web/e2e/web-perf-baseline.mjs) chạy App release với WASM
  `wasm-release` có `perf-probe`. Guest không có `VINK_DEV_PRINCIPAL`. [Fixture #100](../../apps/vink-web/e2e/fixtures/discovery-publications.sql)
  và [#234](../../apps/vink-web/e2e/fixtures/web-perf-journey.sql) tạo 200 tác phẩm và một
  luồng 1.000 nhận xét. Dùng URL chuẩn `/w/<id>/mau-100-kiem-thu-1` cho cả SSR và
  lần mở đầu tiên từ danh sách. Khi quay lại, hàng chưa xác minh ẩn slug tiêu đề.
  Kiểm đúng đường dẫn vừa bấm và chỉ chấp nhận URL chuẩn hoặc `/w/<id>` của cùng tác phẩm.
  Bài một dòng, phân trang thật. Đầu ra ở `target/verify-web/<run-id>/`.
- Cold xóa HTTP cache trước khi tải `/?q=kiem%20thu`. Chrome, OS và PostgreSQL vẫn nóng.
  Warm mở Reader rồi về danh sách trong cùng document. Control history tạo document mới
  với BFCache tắt riêng. Tách khỏi Back của SPA.
- Đọc TTFB, hàng đầu, hydration, văn bản Reader, sẵn sàng thảo luận, long task, layout shift,
  request ledger và Event Timing khi hỗ trợ. Báo median và khoảng của 10 cold + 10 warm.
  p95 chỉ mô tả mẫu nhỏ. Mốc qua CDP có chi phí polling.
- So byte thô, gzip level 6, Brotli q6/q11 và SHA-256 bằng `measureCompressedBytes`.
  Cộng q11 của `vink.css`, `vink_bg.wasm` và **từng** HTML SSR. Nếu WASM tăng hơn phần
  CSS giảm, rà chuỗi utility lặp. Kiểm thời gian build lặp, scope quét, 0 lỗi console/hydration,
  0 lỗi guard và cặp ảnh cùng trạng thái. Không đặt mục tiêu KB cho CSS nguồn.

### Đối chiếu artifact hiện hành

`b76bfbe4` → `903a3303`, Mac mini arm64 24 GiB, macOS 15.6, Rust 1.100.1,
wasm-bindgen 0.2.130, Node 22.15.0, Tailwind 4.3.5. Cùng `build web --release`
(**hydrate thường**, không có perf-probe), cùng helper nén của harness. Mỗi bên có
một lần GET ẩn danh trên PostgreSQL 17.11 scratch riêng, cùng hai fixture, đã xác nhận
200 tác phẩm và 1.000 nhận xét. Byte trong từng ô theo thứ tự gốc / gzip 6 / br6 / br11.

| Artifact | Base | Candidate |
| --- | ---: | ---: |
| CSS | 328224 / 50880 / 45624 / 40325 | 327189 / 50723 / 45471 / 40120 |
| WASM | 12956226 / 3678379 / 2914490 / 2489174 | 12956226 / 3678379 / 2914490 / 2489174 |
| SSR Khám phá | 52008 / 7778 / 6778 / 6098 | 52008 / 7786 / 6786 / 6123 |
| SSR Reader | 220375 / 15283 / 10579 / 9565 | 220375 / 15286 / 10584 / 9572 |

Tổng br11 Khám phá 2.535.597 → 2.535.417 B, Reader 2.539.064 → 2.538.866 B.
WASM giữ nguyên SHA-256. HTML khác digest giữa hai fixture nên chênh lệch nén có nhiễu.
Candidate biên dịch lại CSS trong 617 ms, tái dùng bindgen và editor JS. Base cài mới
compiler nên không so thời gian hai lượt. Đây là delta dọn CSS. **#423 AC-04/05 còn mở**
vì thiếu đối chứng toàn rollout và hành trình release có perf-probe. Launcher macOS trả
`UNSUPPORTED` cho browser. Chạy lại trên cùng host hỗ trợ với hai SHA, cùng fixture và cờ.

## Ngân sách WASM cho standalone (#905)

[Guard release](../../xtask/src/web_split_budget.rs) giới hạn Brotli q11 ở **1.180.000 B**
cho lõi WASM, **1.240.000 B** cho lõi + JS entry + loader + snippets và **2.200.000 B**
cho toàn bộ WASM.

Bản standalone split dựng với `--cfg erase_components` của Leptos. Mỗi kiểu đầu ra dùng chung một bản mã
render thay vì một bản cho từng closure. Trên cùng nguồn ngày 25/12/2026, lõi giảm từ 1.242.774
xuống 1.091.368 B, startup từ 1.261.437 xuống 1.109.992 B và tổng WASM từ 2.439.933 xuống
2.042.807 B.
`wasm-opt -Oz` làm file gốc nhỏ hơn nhưng Brotli q11 lớn hơn 8%, nên không dùng.

`VINK_STANDALONE_PERF_PAIR=1 cargo xtask verify web --scenario standalone --release --capture checks`
đo monolith và split trên hai origin cùng fixture, đảo thứ tự cặp. [Harness](../../apps/vink-web/e2e/web-split-performance.mjs)
dùng 390 × 844, latency 40 ms, 20/4 Mbit/s, 5 mẫu CPU 1× và 20 mẫu 4× cho cold,
reload và reopen. Gate p50 ≤ baseline × 1,10 + 100 ms, p95 ≤ baseline × 1,15 + 100 ms.

## Ngân sách khởi động cho bản SSR + hydrate (#490)

`build web --release` tách mã theo route như bản standalone. Trang chủ, tìm kiếm và Reader chỉ tải
lõi. Route khác tải thêm nhóm của mình, theo bảng `split_group` trong
[routes.rs](../../apps/vink-web/src/routes.rs), rồi mới hydrate HTML của máy chủ. Khi nhóm không tải
được, trang giữ nội dung và liên kết, kèm nút Thử lại. Xếp hạng và tìm tác giả nằm trong lõi vì
máy chủ dựng chúng ngay trong trang Khám phá.

Với bản release tách mã, [xtask](../../xtask/src/build.rs) bật `--cfg erase_components` đồng thời
cho App SSR và gói trình duyệt (`hydrate` hoặc `perf-probe`). Leptos dùng chung mã render và hai phía
dựng cùng cây DOM. Bản dev và bản một khối giữ cách render mặc định.

Cùng guard giới hạn Brotli q11 ở **1.850.000 B** cho lõi, **1.900.000 B** cho lõi + JS khởi động và
**3.450.000 B** cho toàn bộ WASM. `build web --release`, image OCI và lane `perf-baseline --release`
cùng dừng khi vượt. Lane đó thêm `perf-probe` nên lớn hơn bản phát hành một ít, và mở thẳng từng
nhóm route bằng [hydrate-split-smoke](../../apps/vink-web/e2e/hydrate-split-smoke.mjs). Khi chạm
trần, tìm phần mới vào gói trước khi nâng số. `VINK_WASM_SPLIT=0` dựng lại gói một khối để lùi,
với trần **2.850.000 B**.

## Chi phí khởi động của Web Push (#940, #941)

Mốc CSR split `0e69ab20` trên Apple M4 macOS 26.5.2, Chrome Headless 159.0.8154.59,
Rust 1.100.1, bindgen 0.2.130, Node 26.12.0, `build spa --release` có lõi **1.101.202 B**,
startup **1.119.203 B**, tổng WASM **2.023.761 B** Brotli q11. Với 10 cặp guest
390 × 844, CPU 4×, workerd loopback và backend offline, shell cold p50/p95 đạt
303/330 ms và warm 96/100 ms. Chưa đo inbox đăng nhập hay độ trễ provider.
Chạy `browser-smoke.mjs --phase web-push-startup` với hai origin theo
[quy trình stage](edge-frontend-implementation.md#đóng-gói-phát-hành-và-rollback-fe)
và [runbook](../../infra/production/web-push.md).

## Bàn viết sau hydration (#492)

Đo thời gian từ hydrated tới hàng nháp đầu tiên, tách tải lại, tab mới và SPA.
Phiên mang tài khoản, danh sách chờ xác nhận principal. Dùng App đã đăng nhập với
`browser-smoke.mjs --phase desk-startup --base URL --chrome BIN --state FILE --latency 180 --runs 10 --cpu 1`.
Giữ riêng kết quả fixture và Identity thật. Chỉ ghi timing và path API.

## Reader nhiều đoạn (#274)

[Reader](../../apps/vink-web/src/document.rs) giữ toàn văn SSR. Với Default dài hơn 200 đoạn,
`DefaultDocumentHtml` gom 100 đoạn mỗi chunk. Kiểm chọn, tìm, sao chép, in, fragment,
bàn phím và Back qua chunk. [Test PostgreSQL](../../services/vink-app/tests/postgres/document_budget.rs)
và [harness](../../apps/vink-web/e2e/document-budget.mjs) dùng bài thường, Markdown, thơ thụt lề,
NFC/NFD, emoji, escape HTML và stress. Chạy sau `build web --release` với DB scratch.

```sh
DATABASE_URL="${VINK_TEST_DATABASE_URL:?}" VINK_CHROME="${VINK_CHROME:?}" \
  VINK_READER_BUDGET_OUTPUT="$PWD/target/reader-budget-release" \
  cargo test --locked --release -p vink-app --test postgres document_budget::reader_long_document_budget -- --ignored --exact --nocapture
```

Ngưỡng median `tiny_blocks-200000` ở desktop 1440 × 900, 5 mẫu HTTP SSR,
5 cold và 5 warm. SSR ≤ 150 ms, HTML thô ≤ 3,0 MiB và nén ≤ 600 KiB.
Cold FCP/Ready ≤ 1.000 ms, hydrate sau response ≤ 350 ms, tổng long task ≤ 500 ms,
layout + recalc ≤ 250 ms. SPA mở, ổn định và trở lại ≤ 800 ms, đổi cỡ chữ hoặc resize
≤ 250 ms. Theo dõi DOM và bộ nhớ qua 5 vòng. Tách mẫu nhạy cảm CPU 4× ở 390 × 844.
