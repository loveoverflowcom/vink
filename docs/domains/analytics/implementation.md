# Thống kê quản trị · registry triển khai và bàn giao

| Chiều | Trạng thái hiện tại |
| --- | --- |
| Sản phẩm | Q01–Q11 của [Epic #971](https://github.com/loveoverflowcom/vink/issues/971) là quyết định phạm vi theo ủy quyền ngày 09/12/2026. [PRD §20](../../product/requirements.md#20-thống-kê-quản-trị-analytics-r1) giữ mục tiêu; [đặc tả](README.md) giữ ANL-01..12, ANL-M-01..13 và ANL-INV-01..04. ANL-OD-01 và ANL-OD-02 chờ chủ sản phẩm ([từ điển](metric-dictionary.md#quyết-định-còn-chờ-chủ-sản-phẩm)). |
| Registry quyết định | [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) · `PENDING`. Chưa có lời duyệt chỉ đích danh revision/hash này theo [quy tắc signoff](../../decisions/signoffs/decision-registry/VDR-DECISION-SIGNOFF.r1.toml). |
| Kiến trúc | `DESIGN_PROPOSED`: nguồn owner → job trong `vink-worker` → bảng `analytics_*` của App → một phép đọc Staff Protobuf → `apps/vink-admin-web` ([sơ đồ](metric-dictionary.md#bất-biến-và-ranh-giới)). CHOICE-01 `DESIGN_PROPOSED` A theo [số đo #1026](#choice-01--nguồn-lượt-xem); CHOICE-02 còn `OPEN`. |
| Triển khai | `PARTIAL`: luật thuần `services/vink-app/src/domain/analytics/` (#1027); job rollup lượt xem trong `vink-worker` với bảng `analytics_source_state`, `analytics_view_days` (#1028, [chi tiết](#job-và-rollup-lượt-xem-1028)); phép đọc Staff `GET /api/v1/staff/analytics/overview` (`vink.staff.analytics.v1`) với khối lượt xem toàn site có số thật và các khối khác `not_implemented` (#1029, [chi tiết](#staff-api-1029)); fixture và phép đo của #1026 chỉ ở lane test PostgreSQL; trang Admin Hệ thống → Thống kê `/he-thong/thong-ke` đọc overview đó (#1030, [chi tiết](#trang-admin-1030)). |
| Kiểm chứng | Kiểm tĩnh tài liệu (#1025). Unit và property test của luật thuần (#1027): `cargo xtask verify unit app --filter domain::analytics`. Fixture tất định, EXPLAIN và p50/p95 ba cỡ trên PostgreSQL 17, baseline Product release tại `develop@18956e8` (#1026, [số đo](#fixture-và-số-đo-1026)). Test PostgreSQL của rollup lượt xem: `cargo test -p vink-app --test postgres analytics_views` (#1028). Staff API: unit `http::staff_analytics::tests`, PostgreSQL `staff_session::analytics` và inventory quyền Staff, consumer Admin giải mã fixture (#1029). Trang Admin (#1030): unit `api::analytics::tests`, `system::analytics::tests` và Chrome `cargo xtask verify web --scenario admin-analytics` trên App, Identity, worker và PostgreSQL thật. |

## Lát và trạng thái

| Lát | Issue | Owner | Trạng thái |
| --- | --- | --- | --- |
| 1 · Từ điển, SSOT | [#1025](https://github.com/loveoverflowcom/vink/issues/1025) | `docs/domains/analytics` | Tài liệu, merge qua [#1037](https://github.com/loveoverflowcom/vink/pull/1037) |
| 2 · Fixture, EXPLAIN, baseline, CHOICE-01 | [#1026](https://github.com/loveoverflowcom/vink/issues/1026) | Lane test PostgreSQL của App | `IMPLEMENTED` ở lane test: fixture ba cỡ, EXPLAIN, chi phí ghi, baseline Product, CHOICE-01 |
| 3 · Luật thuần | [#1027](https://github.com/loveoverflowcom/vink/issues/1027) | `services/vink-app/src/domain/analytics` | `IMPLEMENTED`, chưa có caller: kỳ, trạng thái, so sánh, ẩn ô, Top-K |
| 4 · Job + rollup lượt xem | [#1028](https://github.com/loveoverflowcom/vink/issues/1028) | `vink-worker`, `analytics_*` | `IMPLEMENTED`, chưa có người đọc: lượt xem toàn site theo ngày Việt Nam, giữ 90 ngày |
| 5 · Staff API | [#1029](https://github.com/loveoverflowcom/vink/issues/1029) | `vink.staff.analytics.v1`, `http/staff_analytics` | `IMPLEMENTED`: overview Protobuf `no-store`, lượt xem toàn site thật, khối khác `not_implemented`; caller là trang Admin của #1030 |
| 6 · Trang Admin | [#1030](https://github.com/loveoverflowcom/vink/issues/1030) | `apps/vink-admin-web/src/system` | `IMPLEMENTED`: `/he-thong/thong-ke`, lối vào từ Hệ thống; bố cục `DESIGN_PROPOSED` ([LayoutSpec](../moderation/admin-layout-spec.md#layoutspec--hệ-thống--thống-kê-1030)) |
| 7 · Nhóm, xu hướng nội dung | [#1031](https://github.com/loveoverflowcom/vink/issues/1031) | Nguồn taxonomy, first publication | `NOT_IMPLEMENTED` |
| 8 · Top Thấm, nhận xét | [#1032](https://github.com/loveoverflowcom/vink/issues/1032) | Nguồn endorsement, discussion | `NOT_IMPLEMENTED` |
| 9 · Người đóng góp, quay lại | [#1033](https://github.com/loveoverflowcom/vink/issues/1033) | Trung gian ≤ 35 ngày | `NOT_IMPLEMENTED` |
| 10 · Tài khoản mới | [#1034](https://github.com/loveoverflowcom/vink/issues/1034) | RPC Identity | `NOT_IMPLEMENTED` |
| 11 · Search không kết quả, CHOICE-02 | [#1035](https://github.com/loveoverflowcom/vink/issues/1035) | `list_works`, bộ đếm | `NOT_IMPLEMENTED` |
| 12 · A/B, E2E, suy giảm | [#1036](https://github.com/loveoverflowcom/vink/issues/1036) | Lane đo, E2E | `NOT_IMPLEMENTED` |

## Lựa chọn kỹ thuật

| ID | Trạng thái | Căn cứ để chốt |
| --- | --- | --- |
| CHOICE-01 · nguồn lượt xem | `DESIGN_PROPOSED` A | [Số đo #1026](#choice-01--nguồn-lượt-xem): tính lại giá trị tuyệt đối theo ngày từ `work_view_days`, không thêm index. Index `(day)` không giảm đáng kể các truy vấn của job mà tăng WAL của lệnh chèn; khóa bẩn từ `work_view_receipts` vẫn phải đối soát bằng A và không phục hồi được sau 24 giờ. |
| CHOICE-02 · bộ đếm Search | `OPEN` | #1035: so p95, RSS và mẫu rơi giữa bộ đếm trong bộ nhớ và hàng đợi `try_send`. |

## Fixture và số đo (#1026)

Lane test PostgreSQL của App; code production không đổi. Output thô nằm ở `target/` của máy đo, còn các bảng dưới đây là tóm tắt.

**Máy và cách chạy.**
- Phần cứng: Linux 6.18, 4 vCPU Intel Xeon 2,10 GHz, 15 GB RAM.
- PostgreSQL 17.12 (`apt.postgresql.org`): mặc định, trừ `shared_buffers=512MB`, `max_connections=200`, `track_io_timing=on`.
- Build: rustc 1.100.1, binary `--release`, đo tại `develop@18956e8` cộng lane này.
- Số đo **warm**: mỗi database test được tạo, nạp và `ANALYZE` trong cùng test, rồi chạy mỗi truy vấn 20 lần sau một lần làm nóng. Không đo cold thật.
- Không đặt ngưỡng đạt/trượt nào. Mốc duy nhất là `statement_timeout` 2 s, giá trị khởi đầu của #1028.

```sh
VINK_ANALYTICS_SIZE=large cargo test --release -p vink-app --test postgres \
    analytics_measurement -- --ignored --nocapture
cargo test -p vink-app --test postgres analytics_fixture
```

### Fixture

[`analytics_fixture.rs`](../../../services/vink-app/tests/postgres/analytics_fixture.rs) sinh mọi giá trị từ seed `vink-analytics-971`, chỉ số hàng và mốc 12:00 ngày 10/12/2026 giờ Việt Nam; không dùng `random()` hay đồng hồ. Guard của schema vẫn chạy, trừ hai trigger đóng dấu `clock_timestamp()` cho lần công khai đầu: chúng bị tắt trong transaction nạp và bật lại trước commit.

| Cỡ | Tác phẩm / tác giả | Lý do | Nạp | Checksum |
| --- | --- | --- | ---: | --- |
| `small` | 1.000 / 100 | Gần catalog dev; đủ mọi hình dạng plan, bảng nằm gọn trong cache | 1,6 s | `640b1ce6bd616b7f49a0aec152f7ed20` |
| `medium` | 10.000 / 600 | Mục tiêu năm đầu: lượt xem theo ngày vượt 150.000 hàng | 11,6 s | `950d3b51678cbfb81582dd85c7840577` |
| `large` | 50.000 / 2.500 | Gấp năm mục tiêu, để thấy plan đổi hình dạng | 58,6 s | `98d4fde0f42135d6ae5563579f10ce20` |

`analytics_fixture_is_reproducible` (không `ignore`) khóa checksum của `small`. `large` được nạp ba lần, cả ba cho cùng checksum. Số hàng mỗi bảng:

| Bảng | small | medium | large |
| --- | ---: | ---: | ---: |
| `works` | 1.000 | 10.000 | 50.000 |
| `publications` | 895 | 8.671 | 43.452 |
| `work_publications` | 1.000 | 10.000 | 50.000 |
| `work_first_publications` | 1.000 | 10.000 | 50.000 |
| `work_metadata_snapshot_tags` | 1.752 | 17.334 | 87.301 |
| `work_view_counting` | 1 | 1 | 1 |
| `work_view_days` | 21.994 | 212.774 | 1.058.456 |
| `work_view_totals` | 895 | 8.682 | 43.531 |
| `work_view_receipts` | 1.598 | 15.291 | 77.037 |
| `work_endorsements` | 4.474 | 43.712 | 219.764 |
| `comments` | 2.464 | 24.362 | 120.177 |

Độ phủ (số hàng của `large`; ba cỡ cùng tỷ lệ):
- Lần công khai đầu: `exact` 41.424, `legacy` 2.526, `unknown` 996, `never_public` 5.054.
- `work_publications`:
  - công khai 43.452;
  - rút sau kiểm duyệt 1.008 (giữ intent, không con trỏ);
  - admin gỡ 486;
  - riêng tư 5.054;
  - 453 tác phẩm không còn đọc được vẫn giữ lượt xem.
- Taxonomy: 4.284 publication chưa có `form` ("Chưa phân loại"); mỗi tác phẩm 0–2 chủ đề gốc.
- Lượt xem: ≥ 90 ngày bucket tính từ mốc thu giữa ngày, nên ngày đầu chỉ có một phần.
- Receipt 24 giờ đủ bốn verdict: `counted` 59.581, `within_window` 12.741, `own_work` 3.490, `not_public` 1.225.
- Thấm: trên revision hiện hành và revision cũ (45.254 trên revision cũ); có Thấm đã rút.
- Nhận xét: gốc và phản hồi ở `pending`/`approved`/`rejected`; có nhận xét bị gỡ bởi kiểm duyệt và bởi tác giả.

**Chưa phủ:** tài khoản đã xóa (`account_deletions` cần binding Identity). #1028 kiểm loại trừ này trên predicate của owner.

### Chi phí đọc nguồn

Mọi điều kiện "tác phẩm còn đọc công khai" đều đi qua `readable_work_publications` của owner (Q10, ANL-10). Bảng ghi p50 / p95 (ms) khi chưa có index theo ngày (A0); hàng quét và buffer lấy từ `EXPLAIN (ANALYZE, BUFFERS)` của `large`. Không có lần đọc nào phải ra đĩa (`shared read` = 0).

| Truy vấn | small | medium | large | Hàng quét · large | Buffer · large |
| --- | ---: | ---: | ---: | ---: | ---: |
| V1 · lượt xem/ngày, 30 ngày, tác phẩm công khai | 3,60 / 5,50 | 30,79 / 33,02 | 98,91 / 104,58 | 1.301.910 | 10.431 |
| V2 · lượt xem theo form, 30 ngày (+ tác phẩm, tác giả) | 8,10 / 8,77 | 78,10 / 87,30 | 477,45 / 500,40 | 1.339.209 | 10.945 |
| V3 · lượt xem một ngày (hôm nay) | 1,21 / 1,39 | 20,87 / 22,63 | 29,55 / 32,67 | 1.058.457 | 7.783 |
| V4 · rollup hôm qua + hôm nay (+ tác phẩm, tác giả) | 3,08 / 3,38 | 21,43 / 24,78 | 82,57 / 90,90 | 1.395.360 | 11.630 |
| V5 · dựng lại 90 ngày (phục hồi, + tác phẩm, tác giả) | 11,07 / 12,67 | 122,53 / 129,36 | 850,57 / 872,67 | 1.251.908 | 10.217 |
| B1 · khóa bẩn từ receipts, 5 phút | 0,36 / 0,56 | 0,42 / 0,76 | 0,92 / 1,52 | 710 | 252 |
| B2 · khóa bẩn từ receipts, 24 giờ + đọc điểm ngày | 2,75 / 3,33 | 28,07 / 30,73 | 85,74 / 89,27 | 1.289.568 | 11.124 |
| E1 · Top 50 Thấm trên publication hiện hành | 8,50 / 10,29 | 77,11 / 87,40 | 243,95 / 254,33 | 646.749 | 894.821 |
| C1 · nhận xét công khai tạo trong 30 ngày | 2,03 / 2,44 | 13,79 / 15,23 | 66,88 / 70,47 | 446.972 | 9.869 |
| C2 · Top 50 nhận xét công khai hiện tại | 3,36 / 4,03 | 20,99 / 24,86 | 124,65 / 137,01 | 308.575 | 8.393 |
| F1 · tác phẩm mới `exact` và tác giả, 30 ngày | 1,72 / 1,96 | 5,46 / 6,87 | 22,77 / 25,08 | 55.739 | 27.877 |
| O1 · bài cũ ≥ 90 ngày có lượt trong 30 ngày | 4,90 / 5,25 | 40,20 / 43,61 | 225,05 / 244,69 | 736.956 | 326.963 |
| T1 · nhóm chính (`form`) của tác phẩm công khai | 1,53 / 2,26 | 9,92 / 11,43 | 57,50 / 60,72 | 230.753 | 2.745 |

Mọi truy vấn ứng viên đều dưới 2 s ở cả ba cỡ; chậm nhất là V5 ở `large` với 0,87 s p95. Ghi chú cho các lát sau:
- E1 đọc nhiều buffer nhất vì Thấm được đếm từ hàng gốc (#1032).
- Với `work_mem` mặc định 4 MB, ba truy vấn phải sort ra đĩa ở `large` (external merge): V5 khoảng 37 MB (#1028), V2 khoảng 20 MB (#1031), E1 khoảng 3 MB (#1032).

So sánh index theo ngày, p50 / p95 (ms). Index không có tác dụng ở `small`, nên bảng chỉ ghi `medium` và `large`.

| Truy vấn | Cỡ | A0 | A1 `(day)` | A2 `(day) INCLUDE (work_id, views)` |
| --- | --- | ---: | ---: | ---: |
| V1 | medium | 30,79 / 33,02 | 22,01 / 24,93 | 24,86 / 33,15 |
| V1 | large | 98,91 / 104,58 | 90,03 / 95,46 | 96,00 / 102,68 |
| V3 | medium | 20,87 / 22,63 | 0,57 / 0,84 | 0,67 / 0,89 |
| V3 | large | 29,55 / 32,67 | 1,28 / 1,42 | 1,81 / 2,15 |
| V4 | medium | 21,43 / 24,78 | 11,30 / 12,96 | 11,74 / 12,06 |
| V4 | large | 82,57 / 90,90 | 61,57 / 64,43 | 63,99 / 70,87 |
| V5 | medium | 122,53 / 129,36 | 119,32 / 134,91 | 121,38 / 127,26 |
| V5 | large | 850,57 / 872,67 | 824,35 / 862,86 | 821,35 / 855,05 |

Kích thước ở `large`: heap `work_view_days` 60,8 MiB, khóa chính 53,9 MiB; A1 thêm 7,1 MiB; A2 thêm 50,9 MiB.

### Chi phí ghi lượt xem

Đây là lệnh ghi của đường record view hiện có: một upsert cho mỗi lượt. Lệnh chèn tạo hàng ngày mới, còn `update +1` cộng vào hàng đã có. Trước mỗi phép đo có `VACUUM`, `CHECKPOINT` và một lượt làm nóng không tính, nên không lệnh nào sinh full-page image (FPI = 0, trừ 2 FPI ở A2 `medium`). Bảng ghi WAL mỗi lệnh và độ trễ p50.

| Phương án | Lệnh | small | medium | large | HOT · large |
| --- | --- | ---: | ---: | ---: | ---: |
| A0 không index | chèn | 313 B · 0,120 ms | 341 B · 0,127 ms | 343 B · 0,113 ms | — |
| A0 không index | update +1 | 233 B · 0,112 ms | 233 B · 0,135 ms | 236 B · 0,127 ms | 2.462/2.500 |
| A1 `(day)` | chèn | 415 B · 0,122 ms | 414 B · 0,098 ms | 408 B · 0,109 ms | — |
| A1 `(day)` | update +1 | 232 B · 0,117 ms | 232 B · 0,113 ms | 231 B · 0,115 ms | 2.498/2.500 |
| A2 `(day) INCLUDE` | chèn | 441 B · 0,123 ms | 441 B · 0,121 ms | 441 B · 0,139 ms | — |
| A2 `(day) INCLUDE` | update +1 | 427 B · 0,130 ms | 478 B · 0,111 ms | 411 B · 0,123 ms | 0/2.500 |

Độ trễ của mọi phương án nằm trong khoảng 0,10–0,14 ms, ngang mức nhiễu. Khác biệt đo được nằm ở WAL, HOT và kích thước index.

### CHOICE-01 · nguồn lượt xem

**`DESIGN_PROPOSED` A:** tính lại giá trị tuyệt đối của từng ngày từ `work_view_days` qua `readable_work_publications`, ngày mới nhất trước, mỗi transaction ngắn 30 ngày. Phương án này:
- không thêm index;
- không ghi thêm gì trên đường record view;
- không đổi ngữ nghĩa Lượt xem.

#1028 triển khai. Đây là lựa chọn kỹ thuật của owner App/worker, không phải quyết định sản phẩm.

- **Đọc.** Index `(day)` (A1) chỉ thắng rõ ở hai truy vấn:
  - V3: một ngày, không lọc tác phẩm (29,6 → 1,3 ms ở `large`).
  - V4: hôm qua + hôm nay (82,6 → 61,6 ms ở `large`, 21,4 → 11,3 ms ở `medium`).

  Với V1 và V5, phép join với điều kiện tác phẩm đủ điều kiện mới quyết định thời gian, nên index giảm dưới 10%; V5 vẫn quét tuần tự.

  Ẩn, rút, xóa tác phẩm hay xóa tài khoản đổi cả những ngày đã qua mà không để lại tín hiệu nào. Vì vậy job phải tính lại cả cửa sổ giữ lại (hình dạng V5), và index không giảm phần việc đó.
- **Ghi.** Phần lợi của index nằm ở worker chạy nền: khoảng 21 ms mỗi lượt V4 ở `large`. Cái giá lại nằm trên đường Product:
  - A1 tăng WAL của lệnh chèn hàng ngày mới từ 313–343 lên 408–415 byte, tức +19% đến +33%, và chiếm thêm 7,1 MiB ở `large`. Update vẫn HOT.
  - A2 tăng WAL của update lên 411–478 byte, mất HOT (0/2.500) và tạo index 50,9 MiB, gần bằng khóa chính.
- **Phục hồi.** V5 ở `large` mất 851 ms p50 / 873 ms p95, dưới `statement_timeout` 2 s. Mỗi chunk 30 ngày của #1028 vào khoảng một phần ba con số đó. Nguồn là bảng owner giữ lâu dài, nên sau sự cố dài một lượt chạy là dựng lại đủ 90 ngày.
- **B · khóa bẩn từ `work_view_receipts`.** B có ba giới hạn:
  - B1 rẻ (0,9 ms ở `large`) nhưng chỉ cho biết tác phẩm/ngày nào có lượt mới. Tổng của ngày vẫn phải cộng lại cả ngày như V4, nên không bớt được phép đọc chính.
  - Ẩn, rút, xóa tác phẩm hay xóa tài khoản không sinh receipt, nên B vẫn cần A để đối soát.
  - Receipt bị dọn sau 24 giờ: worker ngừng quá 24 giờ thì B không tự phục hồi, và receipt không được làm nguồn lịch sử duy nhất.

  Tóm lại, B là A cộng thêm trạng thái mà không giảm chi phí đã đo.
- **Xem lại (đề xuất).** Đo lại A1 nếu một trong hai điều sau xảy ra:
  - #1028 cần tách nhịp "hôm nay" khỏi nhịp dựng lại cửa sổ;
  - một chunk trên dữ liệu thật vượt nửa `statement_timeout`.

  Thêm index khi đó cần một migration riêng, kèm số đo ghi như trên.

### Baseline Product tại `develop@18956e8`

Đây là base cho phép so A/B ở #1036. Điều kiện đo:
- Cây sạch: `git status` rỗng lúc bắt đầu và lúc kết thúc.
- Máy rảnh; ba lệnh chạy nối tiếp trong cùng phiên.
- Toolchain: rustc 1.100.1, wasm-bindgen 0.2.130, Node 22.23.5, Chrome Headless 158.0.8127.88.
- Loopback, không throttle CPU hay mạng.

| Lệnh | Kết quả | Thời gian |
| --- | --- | ---: |
| `cargo xtask build spa --release` | PASS, `pkg_digest=170055beff2a`. Cache Cargo ấm (264 crate tái dùng, 3 crate build lại); riêng bước `rust-wasm` 220 s | 267 s |
| `cargo xtask verify web --scenario standalone --release --capture checks` | PASS (177 kiểm tra) | 557 s |
| `cargo xtask verify web --scenario perf-baseline --release` | PASS, `status=MEASURED`, mọi `verification.*` đều PASS | 843 s |

**Byte và hash.** Tính trên thư mục build, dùng `node:zlib` (gzip 6, Brotli 11) và SHA-256.

| Gói · tệp | Gốc | gzip 6 | Brotli 11 | SHA-256 (16 ký tự đầu) |
| --- | ---: | ---: | ---: | --- |
| CSR split · 21 tệp WASM | 9.683.289 | 2.787.322 | 2.082.030 | — |
| CSR split · `vink_bg.wasm` | 5.347.102 | 1.535.372 | 1.104.200 | `0d1ad019e23990fb` |
| CSR split · 6 tệp JS | 511.859 | 150.421 | 126.907 | — |
| CSR split · `vink.css` | 300.935 | 46.743 | 37.181 | `c89afdfe62323fe4` |
| SSR + hydrate (`perf-probe`) · `vink_bg.wasm` | 12.432.290 | 3.539.010 | 2.401.682 | `f4edad10d00adb09` |
| SSR + hydrate · `vink.js` | 126.704 | 17.796 | 14.273 | `7d48410079e8b544` |
| SSR + hydrate · `vink-editor.js` | 374.957 | 128.423 | 108.863 | `6dc5a294756b1590` |
| SSR + hydrate · `vink.css` | 300.314 | 46.610 | 37.015 | `096ea4900a109970` |

Ngân sách split hiện hành (Brotli 11): lõi 1.103.489 B, khởi động 1.121.533 B, toàn bộ WASM 2.081.319 B. Cả ba dưới ceiling của [`web_split_budget.rs`](../../../xtask/src/web_split_budget.rs). HTML SSR:
- Khám phá có lọc: 53.148 B gốc / 6.133 B Brotli 11;
- Reader nóng: 219.513 / 9.421 B.

**Request ledger** (`perf-baseline`, corpus 200 tác phẩm / 1.000 nhận xét, digest `4ad1c789`):
- Mỗi lần cold: 1 document (53.310 B), 15 bundle (13.277.127 B) và 1 session.
- Mười lần warm: 1 Reader, 20 Thấm công khai, 10 trang thảo luận, 10 request khác.
- Mười lần quay lại Khám phá: 10 catalog.

**Độ trễ** (n = 10 mỗi phân phối, ms):

| Phân phối | min | p50 | p95 lab | max |
| --- | ---: | ---: | ---: | ---: |
| Cold: TTFB của SSR | 13,8 | 18,3 | 28,1 | 28,1 |
| Cold: nội dung đầu tiên | 45,8 | 60,0 | 80,6 | 80,6 |
| Cold: hydrate xong | 202,4 | 224,8 | 480,3 | 480,3 |
| Cold: tổng (wall) | 247,0 | 296,8 | 507,7 | 507,7 |
| Warm: điều hướng client tới Reader | 52,7 | 66,7 | 222,6 | 222,6 |
| Warm: trang thảo luận | 115,4 | 177,6 | 224,6 | 224,6 |
| Warm: quay lại Khám phá | 56,8 | 65,7 | 116,2 | 116,2 |

Với 10 mẫu, p95 và p99 theo nearest-rank đều bằng max, nên không có p99 riêng. Cold wall dao động 261 ms giữa các mẫu, nên harness này không phân biệt được chênh 1 ms. Output thô của máy đo nằm ở `target/verify-web/<run>/perf-baseline/web-perf-baseline.json`.

### Ngân sách đề xuất · chờ duyệt

Theo [decision reading ANL-12](README.md), cách đo và mọi ngưỡng bổ sung là đề xuất của #1026. Chúng chỉ có hiệu lực khi chủ sản phẩm duyệt VDR-ADMIN-ANALYTICS hoặc một revision sau. Đến lúc đó, bảng dưới là cách so, không phải ngưỡng đạt/trượt.

| Mục | Đề xuất | Cách so ở #1036 |
| --- | --- | --- |
| Byte Product | 0 byte thêm (ANL-12): mọi tệp WASM/JS/CSS của hai gói trên cùng SHA-256 với base, khi khoảng base..head không có commit nào ngoài Analytics chạm `apps/vink-web` hay dependency của nó | Manifest như bảng trên. Hash khác vì commit ngoài Analytics thì dựng base mới ngay trước commit Analytics đầu tiên |
| Request Product | Ledger cold/warm trùng base theo loại và số lượng | `transport` của `web-perf-baseline.json` |
| SQL Product | 0 câu thêm mỗi lần đọc, ghi hay tìm (ANL-12) | Chưa đo ở base (`NOT_RUN`): cần bộ đếm SQL theo request ở #1036 |
| Độ trễ Product | Tăng p95 dưới 1 ms (ANL-12) | Harness 10 mẫu không phân giải được 1 ms: ghi "chưa kết luận", trừ khi có phép đo nhiều mẫu hơn |
| Job | Mỗi statement dưới `statement_timeout` 2 s ở `large`; chunk ≤ 30 ngày | `EXPLAIN` và thời gian lượt chạy của #1028 |

## Job và rollup lượt xem (#1028)

Migration [`20261228000000_analytics_views.sql`](../../../services/vink-app/migrations/20261228000000_analytics_views.sql) thêm hai bảng do migrator App sở hữu:
- `analytics_source_state`: một hàng cho mỗi nguồn, gồm `coverage_from`, `watermark`, loại lỗi hữu hạn (`timeout`, `lock`, `storage`), `disabled_at` và lease.
- `analytics_view_days`: một hàng cho mỗi ngày Việt Nam, gồm lượt xem, số tác phẩm và số tác giả đóng góp (input của luật công bố #1027, không hiển thị trực tiếp), cùng `computed_at`.

Không có cột nào theo tác phẩm, tác giả hay người đọc. Product không đọc hai bảng này. Rollback: [`migrations-rollback/20261228000000_analytics_views.down.sql`](../../../services/vink-app/migrations-rollback/20261228000000_analytics_views.down.sql), chỉ là dữ liệu dẫn xuất; lượt chạy sau của worker mới dựng lại từ nguồn.

[`persistence::analytics::pass`](../../../services/vink-app/src/persistence/analytics.rs) chạy theo CHOICE-01 A:
1. **Nhận lease 2 phút.** Worker thứ hai thấy lease còn hạn thì bỏ lượt, không chạy chồng. Lease tự hết hạn nếu worker chết. Lượt đọc đồng hồ database làm watermark và đọc `work_view_counting.started_at` làm `coverage_from`.
2. **Tính lại từng chunk.** Cửa sổ giữ lại (≤ 90 ngày, không trước ngày bắt đầu đếm) được tính lại, ngày mới nhất trước, mỗi chunk 30 ngày trong một transaction ngắn:
   - `statement_timeout` 2 s, `lock_timeout` 100 ms;
   - plan riêng cho từng chunk (`force_custom_plan`): plan chung sau năm lần prepare làm lượt `large` chậm từ 1,0 s lên 1,6 s;
   - mỗi ngày nhận giá trị tuyệt đối đọc qua `readable_work_publications` tại snapshot của câu lệnh, kể cả ngày bằng 0;
   - snapshot cũ hơn không ghi đè hàng mới hơn (`computed_at`);
   - giữa các chunk, worker nhường luồng.
3. **Transaction cuối:**
   - xóa tối đa 500 hàng của các ngày quá 90 ngày;
   - ghi `coverage_from`;
   - đẩy `watermark` lên thời điểm bắt đầu lượt;
   - xóa lỗi và trả lease.

Lượt lỗi rollback transaction đang mở, giữ watermark cũ và ghi loại lỗi, không ghi thông điệp. Log chỉ có số đếm, thời gian và loại lỗi; không có ID, nội dung hay SQL.

**Khác chữ của issue.** Issue yêu cầu bucket, checkpoint và độ phủ trong cùng transaction. Ở đây checkpoint của từng ngày (`computed_at`) ghi cùng transaction với bucket của nó, còn watermark của nguồn chỉ tiến sau khi mọi chunk đã commit. Hệ quả:
- một chunk rollback không để lại checkpoint;
- một ngày đã commit luôn là giá trị trọn vẹn tại snapshot của nó;
- watermark là cận dưới cho cả khối.

Cách này giữ mỗi transaction dưới nửa giây ở `large`, thay vì một transaction 1 s cho cả 90 ngày.

**Vận hành.**
- `VINK_WORKER_ANALYTICS=enabled|disabled`, mặc định `enabled`, giống `VINK_WORKER_REPUTATION`.
- Nhịp 5 phút. Lượt lỗi thử lại sau 30 s, gấp đôi mỗi lần, tối đa bằng nhịp.
- `disabled` chỉ ghi `disabled_at` rồi kết thúc job, nên Product và các job khác chạy như cũ.
- Job lỗi hay panic không làm supervisor thoát. Hàng rào khôi phục và tín hiệu dừng hủy job như các job khác.
- `jobs=` trong log khởi động có `analytics`.

**Số đo** (fixture #1026, cùng máy và PostgreSQL 17.12, binary debug; thời gian chủ yếu nằm ở PostgreSQL). Mỗi lượt gồm 90 ngày, 3 chunk, 20 lần lặp:

| Cỡ | Lượt đầu, bảng rỗng (ms) | Lặp lại p50 / p95 (ms) | Chunk mới nhất / cũ nhất, `EXPLAIN ANALYZE` (ms) |
| --- | ---: | ---: | ---: |
| `small` | 79,9 | 27,1 / 32,6 | 6,6 / 12,3 |
| `medium` | 200,7 | 181,2 / 194,9 | 80,3 / 68,7 |
| `large` | 1.142,1 | 1.071,8 / 1.102,0 | 463,7 / 427,2 |

- Ở `large`, mỗi chunk sort ra đĩa khoảng 11–13 MB với `work_mem` 4 MB. Tăng `work_mem` lên 32 MB trong transaction chỉ bớt khoảng 5%, ngang nhiễu, nên không thêm.
- Độ trễ watermark tối đa là một nhịp (5 phút) cộng thời gian một lượt, dưới ngưỡng tươi 15 phút của [từ điển](metric-dictionary.md).

```sh
VINK_ANALYTICS_SIZE=large cargo test -p vink-app --test postgres \
    analytics_views_measurement -- --ignored --nocapture
```

**Test** ([`analytics_views.rs`](../../../services/vink-app/tests/postgres/analytics_views.rs), oracle tính bằng Rust từ hàng nguồn):

| Test | Kiểm |
| --- | --- |
| `views_rollup_matches_the_source` | Tổng theo ngày khớp nguồn qua hai kỳ, sau retry, sau đổi revision (không reset lượt xem), khi rút rồi công khai lại. Không có cột định danh hay khóa ngoại tới bảng owner |
| `a_day_without_views_is_zero_and_before_counting_is_absent` | Trước khi đếm: không hàng nào. Ngày đã tính mà không có lượt: hàng 0 |
| `overlapping_failed_and_restarted_passes_converge` | Hai lượt chồng nhau, lease hết hạn, lỗi khóa ở chunk cũ nhất sau khi chunk mới đã commit, restart, dữ liệu đến muộn, dựng lại; snapshot cũ không ghi đè hàng mới |
| `hidden_withdrawn_or_deleted_works_leave_the_rollup` | Rút, admin gỡ, xóa tác phẩm rồi chạy lại: số không quay lại |
| `retention_switch_and_failure_isolation` | Dọn quá 90 ngày đúng biên; `disabled`; vòng lặp gặp lỗi khóa vẫn chạy, ghi `lock` và dừng sạch |
| `the_migration_rolls_back_and_reapplies_over_populated_data` | Rollback trên database có dữ liệu giữ hàng owner; áp lại rồi lượt sau dựng lại đúng |

Danh sách migration trong các test nâng cấp database cũ (`saved_works`, `reputation_statistics`, `first_publication`, `canonical_document`) có thêm migration này.

## Staff API (#1029)

`GET /api/v1/staff/analytics/overview?period=today|7d|30d` ([hợp đồng](../../../services/vink-app/contracts/http/v1/README.md#thống-kê-staff-1029), [proto](../../../services/vink-app/contracts/http/v1/proto/vink/staff/analytics/v1/analytics.proto), [fixture](../../../services/vink-app/contracts/http/v1/fixtures/staff.analytics.overview.json)). Catalog `staff.analytics.overview`: surface `staff`, caller duy nhất `vink-admin-web`, `protobuf_dual`, `cacheable = false`. Binding sinh cho App và Admin; `apps/vink-web` không có schema, client hay feature Analytics.

**Quyền.** Route nằm trong `staff_business` của router Staff, sau `StaffAdmin` (phiên Staff đúng purpose + ghế Admin hiện hành, đọc lại mỗi request, ADM-01@r3) và `with_staff_policy` (`Cache-Control: no-store`, Origin Staff). Lỗi quyền chặn cả response, không có số nào trong body. Ghế bị thu hồi thì lần đọc kế tiếp bị từ chối.

**Hình dạng wire (lựa chọn kỹ thuật của lát này).**
- `Overview` có kỳ, ngày đầu/cuối, kỳ so sánh (vắng với hôm nay) và sáu khối: lượt xem, nội dung, phản hồi, thành viên, tìm kiếm, liên kết traffic. Không có giờ tạo response, để fixture tất định; `as_of` là watermark thật của nguồn.
- Mỗi số là `Count`/`Rate`/`Table` với đúng một `Status` (tám trạng thái của từ điển). `value`, `numerator`, `denominator` chỉ có khi trạng thái là `observed`, `partial` hay `stale`; `Cell` của #1027 bỏ giá trị ở mọi trạng thái khác nên 0 thật và số thiếu khác nhau trên wire.
- `Status` mang `as_of`, `coverage_from`, khoảng phủ nửa mở `[covered_from, covered_until)` của `partial` và `reason` hữu hạn. Lý do lỗi của job chỉ đi kèm số `stale`, `unavailable` hay `disabled`; số tươi hay bị ẩn không mang lý do.
- `Change` mã hóa `compare::Change`/`NotComparable`, giữ tử/mẫu, không làm tròn. Số không so theo kỳ (người đóng góp theo cửa sổ, tỷ lệ quay lại, mẫu Search bị mất, từng ngày) không có `change`.
- Bảng nhóm và Top chỉ có `Status` ở lát này; #1031–#1032 thêm hàng (thêm field là thay đổi không phá wire).
- Traffic chỉ có `dashboard_url` tùy chọn: không có số nên không có trạng thái số; có hay vắng chính là trạng thái cấu hình. Server không gọi URL đó và không giữ token.

**Khối lượt xem.** Một transaction `READ ONLY, REPEATABLE READ` với `statement_timeout` 2 s đọc `analytics_source_state` và các hàng `analytics_view_days` từ đầu kỳ so sánh tới cuối kỳ (60 ngày cho kỳ 30 ngày, trong 90 ngày giữ lại), nên hàng và watermark dùng để xét chúng cùng một snapshot. Không đọc bảng owner nào.
- Nguồn: `disabled_at` khác NULL → `disabled` (`job_disabled`). Lỗi đã ghi mà chưa từng có watermark → `unavailable` (`source_*`). Còn lại `reading::assess` quyết định `observed`/`partial`/`stale`/`not_collected` theo `coverage_from`, watermark và `STALE_AFTER`.
- Mỗi ngày của kỳ được xét như một kỳ riêng. Ngày nguồn nói đã phủ mà không có hàng là mâu thuẫn: cả khối `unavailable` (`inconsistent`), không công bố gì.
- **Công bố.** Rollup chỉ có số tác phẩm/tác giả phân biệt theo ngày. Tổng kỳ được xét bằng max theo ngày, là cận dưới của số phân biệt trong kỳ (hợp không nhỏ hơn phần nào), nên chỉ có thể ẩn thừa, không lộ. Các ngày là phân hoạch của tổng và đi qua `disclose_views(total, days)`. Chuỗi ngày là tất cả hoặc không: chỉ hiện khi không ngày nào phải ẩn, ngược lại chỉ công bố tổng. Lý do: cùng một ngày thuộc cả kỳ 7 và 30 ngày tại cùng đồng hồ request; nếu mỗi kỳ tự chọn ngày ẩn bổ sung, một ngày bị ẩn cạnh ngày nhỏ ở response này có thể hiện ở response kia, và ngày nhỏ suy ra được từ tổng (test `a_small_day_stays_hidden_in_every_period_that_contains_it`). Kỳ so sánh bị ẩn khi tổng của nó không qua ANL-03, và khi đó không công bố chênh lệch.
- **Giới hạn còn lại (chưa giải ở lát này).** Tổng của các kỳ trượt công bố vào những ngày khác nhau, và số “Hôm nay”, vẫn khác nhau đúng bằng từng ngày: ghép response theo thời gian có thể suy ra lượt xem của một ngày dưới ngưỡng. Đây là giới hạn của kỳ ANL-02 trước ANL-03 ở mức toàn site, chỉ đáng kể khi cả site có dưới 5 tác phẩm hoặc 3 tác giả được đọc trong một ngày. Cần chủ sản phẩm chọn (chấp nhận ở mức toàn site, hay ẩn cả tổng khi kỳ chứa ngày nhỏ) khi duyệt VDR-ADMIN-ANALYTICS; #1031 gặp cùng câu hỏi ở mức nhóm.
- Hệ quả của ANL-03: 0 lượt xem thật luôn dưới ngưỡng 5 tác phẩm/3 tác giả, nên hiện là `suppressed`, không phải `observed` 0. Wire vẫn phân biệt: `value` 0 chỉ có khi trạng thái cho hiện số (test `zero_is_a_value_and_a_missing_number_is_not`).

**Giới hạn đọc và cờ server.**
- ≤ 2 connection: `StaffAnalytics` trong `AppState` giữ một `tokio::sync::Semaphore` 2 permit trên pool hiện có của App; mỗi lần đọc một khối giữ một permit và một connection, không mở pool hay connection mới. Chờ permit quá 1 s → `unavailable` (`read_capacity`); cả lần đọc (lấy connection, câu lệnh, commit) quá 3 s hoặc `statement_timeout` → `read_timeout`; lỗi DB khác → `read_failed`. Log chỉ ghi khối và loại lý do.
- `VINK_STAFF_ANALYTICS=enabled|disabled` (mặc định `enabled`): `disabled` trả mọi số là `disabled` (`serving_disabled`) và không đọc DB; đây là cờ ngừng phục vụ số đã cũ hay sai mà không cần tắt job. `VINK_STAFF_ANALYTICS_TRAFFIC_URL`: https, không userinfo, ≤ 512 byte; sai thì `vink-app serve` không khởi động, thông báo lỗi không nhắc lại URL.

**Test.**

| Test | Kiểm |
| --- | --- |
| `http::staff_analytics::tests` (unit) | Allowlist kỳ; fixture JSON/`.pb` cùng một giá trị; `observed` với chênh lệch tử/mẫu; ngày nhỏ ẩn cả chuỗi ngày ở mọi kỳ chứa nó; kỳ dưới ngưỡng bị ẩn kèm chênh lệch; `partial`, `not_collected`, `stale` có lý do; nguồn lỗi, job tắt, tắt phục vụ, timeout, hết permit, mâu thuẫn → không giá trị và chỉ đổi khối lượt xem; hôm nay không so; khối chưa có nguồn là `not_implemented`, không 0 |
| `staff_session::analytics` (PostgreSQL) | Guest, phiên Product, moderator không ghế, Staff không ghế bị từ chối; Admin nhận JSON và Protobuf `no-store`; thu hồi ghế rồi đọc lại bị từ chối; kỳ sai, tham số drill-down/export → 422, không có route export; JSON và byte Protobuf khớp fixture; số của rollup do `persistence::analytics::pass` dựng từ fixture `small` của #1026 (7 và 30 ngày, chênh lệch, hôm nay); trạng thái trên PG thật: chưa chạy, lỗi trước watermark, job tắt, watermark cũ, phủ một phần, tắt phục vụ không đọc DB, bảng hỏng, hết permit, khóa quá `statement_timeout` |
| `api_only_staff_methods_admit_one_purpose_and_retire_platform_aliases` | Route mới trong inventory quyền Staff: wrong origin, Bearer, sai purpose, Identity lỗi, cookie trộn, không ghế; không có alias Product |
| `config::tests::staff_analytics_*`, Admin `receives_the_staff_analytics_overview` | Parse cờ và URL; Admin giải mã fixture `.pb` của provider |

## Trang Admin (#1030)

Route `/he-thong/thong-ke` của `apps/vink-admin-web`, vào từ thẻ “Thống kê” trên trang Hệ thống; không có mục
điều hướng cấp một mới. Bố cục theo [LayoutSpec Thống kê](../moderation/admin-layout-spec.md#layoutspec--hệ-thống--thống-kê-1030)
(`DESIGN_PROPOSED`, chưa có mốc thị giác được duyệt). Trang chỉ đọc `GET /api/v1/staff/analytics/overview`
qua binding sinh `vink.staff.analytics.v1` (Protobuf, JSON khi rollback codec), không thêm nguồn số nào.

**Mã.**
- [`api/analytics.rs`](../../../apps/vink-admin-web/src/api/analytics.rs): mô hình của trang. Giá trị chỉ đọc được
  qua `Count::shown`/`Rate::shown`, trả số khi trạng thái là `observed`, `partial` hay `stale`; số wire gửi kèm
  trạng thái khác bị bỏ. Trạng thái, lý do hay so sánh vắng hoặc chưa biết thành `Unknown`, không thành 0.
  Kỳ `unspecified` làm cả response hỏng. Liên kết traffic chỉ hiện khi là URL `https://` không khoảng trắng.
- [`system/analytics.rs`](../../../apps/vink-admin-web/src/system/analytics.rs): chữ của từng trạng thái, lý do
  và so sánh; giờ Việt Nam; phần trăm; dòng kỳ; `Reader` giữ kỳ đang chọn, overview đang hiện và vé đọc mới nhất.
- [`system/analytics_page.rs`](../../../apps/vink-admin-web/src/system/analytics_page.rs): trang, khối, ô số, bảng ngày.

**Lựa chọn kỹ thuật (`open_technical` của #1030).**
- Bố cục A: một cột khối, ô số tự xếp; so sánh với lưới hai cột trong LayoutSpec.
- Kỳ sống trong trang, mặc định 7 ngày. Không đưa vào URL, không ghi browser storage; mở lại trang thì về 7 ngày.
- Chuỗi ngày là bảng (Ngày | Lượt xem), không có biểu đồ. Khi không ngày nào có số và mọi ngày cùng một trạng
  thái, một câu thay bảng (“Ẩn vì mẫu nhỏ ở cả 30 ngày”). Ngày `partial`/`stale` ghi kèm “thiếu một phần”/“số cũ”.
- Phần trăm tính từ tử/mẫu trên wire, một chữ số thập phân, làm tròn nửa đơn vị ra xa 0, dấu thập phân phẩy và dấu
  trừ U+2212. Tỷ lệ luôn có dòng tử/mẫu; chênh lệch luôn có số tuyệt đối. Mẫu bằng 0 thì không có tỷ lệ.
- Ngày và giờ hiện theo UTC+7 cố định (Việt Nam không có giờ mùa hè), không theo múi giờ thiết bị, vì App cắt kỳ
  theo `Asia/Ho_Chi_Minh`.
- Mỗi lần đọc có vé (số thứ tự, kỳ, phạm vi phiên). Đổi kỳ gỡ ngay số của kỳ cũ; response khác vé, khác kỳ hay khác
  phiên bị bỏ. Đọc lại cùng kỳ mà lỗi thì giữ số đang hiện và nói đó là lần đọc trước. 401 hay mất ghế đưa về cổng
  phiên; số bị gỡ cùng shell.

**Kiểm chứng.**

| Test | Kiểm |
| --- | --- |
| `api::analytics::tests` (unit Admin) | Fixture `.pb` và JSON của provider giải mã như nhau; giá trị cạnh trạng thái không cho số không bao giờ hiện; trạng thái/lý do/so sánh lạ thành `Unknown`; kỳ lạ không phải overview; chỉ liên kết https |
| `system::analytics::tests` (unit Admin) | Giờ Việt Nam bất kể múi giờ máy; làm tròn phần trăm; mọi trạng thái không có số là chữ, 0 thật là “0 lượt xem”; câu so sánh chỉ cạnh số; ghi chú phủ nửa mở, mốc cập nhật, lý do; fixture đọc như LayoutSpec; vé đọc bỏ response muộn của kỳ hay phiên cũ |
| `cargo xtask verify web --scenario admin-analytics` (Chrome, opt-in) | Pha `admin-analytics`: App, Identity, `vink-worker` và PostgreSQL scratch thật. Gieo 6 tác phẩm công khai của 3 tác giả, lượt xem từng ngày từ mốc đếm 10 ngày trước. Lượt đầu của worker thất bại vì khóa thật (`unavailable`, `source_lock`); lượt sau dựng rollup. So số trên trang với response và với tổng SQL trên `work_view_days`: 7 ngày `observed` với bảng 7 ngày, 30 ngày `partial` với ngày `not_collected`, hôm nay tạm tính. Response 7 ngày về sau khi đã chọn 30 ngày bị bỏ; bàn phím từ Hệ thống ở 390 px, chữ 200%; không cuộn ngang ở 320/390/834/1440 px; lượt lỗi sau đó giữ số (còn mới nên không kèm lý do); watermark quá 15 phút thì 7 ngày là `stale`, “Số cũ, cập nhật lúc …” kèm lý do `source_lock`, các khối khác không đổi; job tắt (`job_disabled`); storage rỗng; đăng xuất và mất ghế khi đang đọc không để lại số. Pha `admin-analytics-off`: `VINK_STAFF_ANALYTICS=disabled` và một URL traffic https: mọi kỳ “Đang tắt” (`serving_disabled`), liên kết mở tab mới với `rel="noopener noreferrer"` |

## Luật thuần (#1027)

Module `domain::analytics` không đọc đồng hồ, DB hay mạng: `now` và độ phủ của nguồn là tham số. Test kiểm điều này bằng cách quét mã nguồn.

| Module | Quyết định |
| --- | --- |
| `period` | Ngày Việt Nam theo `VIEW_DAY_OFFSET` của Lượt xem. Kỳ 7/30 ngày trọn kết thúc ở ngày đã hết. Hôm nay tính tới watermark. Kỳ trước liền kề cùng độ dài. |
| `reading` | Một `Status` cho mỗi số, theo thứ tự ưu tiên: chưa có nguồn, tắt, lỗi, chưa thu, ẩn, thiếu một phần, cũ, đã quan sát. `Cell` bỏ giá trị khi trạng thái không cho hiện số. Ngưỡng cũ `STALE_AFTER` = 15 phút. |
| `compare` | Chênh lệch tuyệt đối và `Ratio` giữ tử/mẫu. Từ 0 lên là `New`; hai số 0 là `Unchanged`. Không so khi một bên tạm tính, ẩn, lỗi hoặc thiếu kỳ. |
| `disclosure` | `MIN_WORKS` 5, `MIN_AUTHORS` 3, `MIN_COHORT` 10, `MIN_SEARCH_REQUESTS` 20. Tập ẩn của một phân hoạch rỗng hoặc có ít nhất hai ô. Phần còn lại lớn hơn 0 và qua ngưỡng theo cận dưới (một ô ẩn phải tự đạt ngưỡng); với cohort, phần còn lại phải vừa có người quay lại vừa có người không quay lại. Không còn ô nào hiện được thì chỉ trả tổng. Bảng hai chiều không thuộc luật này. |
| `top` | Mỗi bảng một đơn vị. Xếp giảm dần, hòa theo khóa tăng dần, bỏ giá trị 0. |
