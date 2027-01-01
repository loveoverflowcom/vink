# Thống kê quản trị · registry triển khai và bàn giao

| Chiều | Trạng thái hiện tại |
| --- | --- |
| Sản phẩm | Q01–Q11 của [Epic #971](https://github.com/loveoverflowcom/vink/issues/971) là quyết định phạm vi theo ủy quyền ngày 09/12/2026. [PRD §20](../../product/requirements.md#20-thống-kê-quản-trị-analytics-r1) giữ mục tiêu; [đặc tả](README.md) giữ ANL-01..12, ANL-M-01..13 và ANL-INV-01..04. [Lựa chọn triển khai](metric-dictionary.md#các-lựa-chọn-triển-khai-r1) cho #1033 dùng ngày quay lại trong kỳ và chỉ cho nạp dữ liệu mẫu ở local (ANL-OD-02). |
| Registry quyết định | [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) và [@r2](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r2.toml) (Q03, phân biệt thẻ Product và Thống kê) đều `PENDING`. Chưa có revision có hiệu lực theo [quy tắc signoff](../../decisions/signoffs/decision-registry/VDR-DECISION-SIGNOFF.r1.toml). |
| Kiến trúc | `DESIGN_PROPOSED`: nguồn owner → job trong `vink-worker` → bảng `analytics_*` của App → một phép đọc Staff Protobuf → `apps/vink-admin-web` ([sơ đồ](metric-dictionary.md#bất-biến-và-ranh-giới)). CHOICE-01 `DESIGN_PROPOSED` A theo [số đo #1026](#choice-01--nguồn-lượt-xem); CHOICE-02 `DESIGN_PROPOSED` A theo [số đo #1035](#choice-02--bộ-đếm-search). Ngoại lệ của Search: `vink-app serve` tự đếm và flush, không qua job. |
| Triển khai | `PARTIAL`: luật thuần `services/vink-app/src/domain/analytics/` (#1027); job rollup lượt xem trong `vink-worker` với bảng `analytics_source_state`, `analytics_view_days` (#1028, [chi tiết](#job-và-rollup-lượt-xem-1028)); phép đọc Staff `GET /api/v1/staff/analytics/overview` (`vink.staff.analytics.v1`) với khối lượt xem toàn site có số thật (#1029, [chi tiết](#staff-api-1029)), thêm bảng nhóm chính, chủ đề gốc và khối nội dung (#1031, bảng `analytics_view_group_days`, `analytics_view_atom_days`, `analytics_content_windows`, [chi tiết](#nhóm-và-xu-hướng-nội-dung-1031)); khối phản hồi từ nguồn riêng `responses`: Top Thấm, Top nhận xét công khai và nhận xét còn công khai theo kỳ (#1032, bảng `analytics_comment_days`, `analytics_top_works`, [chi tiết](#top-thấm-và-nhận-xét-1032)); khối thành viên từ nguồn riêng `contributors`: người đóng góp DAU/WAU/MAU và quay lại đóng góp D1/D7/D30 (#1033, bảng `analytics_contributor_days` chỉ cho job, `analytics_contributor_windows`, `analytics_contributor_returns`, [chi tiết](#người-đóng-góp-và-quay-lại-1033)); khối tìm kiếm từ bộ đếm thụ động trong `vink-app serve`: tỷ lệ tìm tác phẩm không có kết quả, mẫu bị mất và nhóm từ 20 mẫu (#1035, bảng `analytics_search_state`, `analytics_search_days`, `analytics_search_group_days`, `analytics_search_gaps`, [chi tiết](#tìm-kiếm-không-có-kết-quả-1035)); tài khoản mới từ `identity_accounts` (#1034); fixture và phép đo của #1026 chỉ ở lane test PostgreSQL; trang Admin Hệ thống → Thống kê `/system/analytics` đọc overview đó (#1030, [chi tiết](#trang-admin-1030)). |
| Kiểm chứng | Kiểm tĩnh tài liệu (#1025). Unit và property test của luật thuần (#1027): `cargo xtask verify unit app --filter domain::analytics`. Fixture tất định, EXPLAIN và p50/p95 ba cỡ trên PostgreSQL 17, baseline Product release tại `develop@18956e8` (#1026, [số đo](#fixture-và-số-đo-1026)). Test PostgreSQL của rollup lượt xem: `cargo test -p vink-app --test postgres analytics_views` (#1028); nhóm và cửa sổ nội dung: `analytics_groups` (#1031); nguồn phản hồi: `analytics_responses` (#1032); người đóng góp: `analytics_contributors` (#1033); mẫu tìm kiếm: `analytics_search` và unit `analytics_search::tests` (#1035). Staff API: unit `http::staff_analytics::tests`, PostgreSQL `staff_session::analytics` và inventory quyền Staff, consumer Admin giải mã fixture (#1029). Trang Admin (#1030): unit `api::analytics::tests`, `system::analytics::tests` và Chrome `cargo xtask verify web --scenario admin-analytics` trên App, Identity, worker và PostgreSQL thật. |

## Thống kê cộng đồng (#1294)

[Quy tắc từng chỉ số](../accounts/bot-accounts.md#chỉ-số-trong-thống-kê) áp dụng trong App và Worker.
[Mỗi thành viên](../../../services/vink-app/migrations/20270116000000_analytics_members.sql)
phải có `principals.kind = 'member'`. Worker dùng `analytics_members` để lọc chủ bài trước khi
gom lượt xem theo ngày, nhóm và tổ hợp. `analytics_member_publications` chọn bài đọc được của cùng
tập thành viên cho cửa sổ nội dung và Top. Hai bảng Top dùng chung tập này trong một câu lệnh.
M-09 xét người viết nhận xét. M-11 và M-12 xét người đóng góp. Cả ba vẫn tính hoạt động hợp lệ
của thành viên dưới bài bot. Identity chỉ đếm `accounts`. Tìm kiếm giữ quy tắc hiện hành.

**Nâng cấp.** Dừng Worker cũ trước khi chạy migration App rồi khởi động App và Worker cùng phiên bản.
Nếu đã có bot, migration thu hồi lease, xóa mốc và dữ liệu dẫn xuất của `views`, `responses` và
`contributors`. Staff chờ từng nguồn tính lại để tránh lộ nhóm nhỏ từ số cũ. Vòng đầu dựng lại
tối đa 90 ngày, riêng ngày đóng góp giữ 35 ngày. Không cần chạy bù riêng. Khi chưa có bot, số cũ
vẫn dùng được. [Quay lui](../../../services/vink-app/migrations-rollback/20270116000000_analytics_members.down.sql)
chỉ khi chưa có bot, vì bản cũ có thể tính bot vào ngưỡng ẩn. Nếu đã có bot, tắt phục vụ Thống kê và
sửa tiếp trên schema mới. Giữ nguyên dữ liệu Product, nguồn tài khoản và tìm kiếm.

## Lát và trạng thái

| Lát | Issue | Owner | Trạng thái |
| --- | --- | --- | --- |
| 1 · Từ điển, SSOT | [#1025](https://github.com/loveoverflowcom/vink/issues/1025) | `docs/domains/analytics` | Tài liệu, merge qua [#1037](https://github.com/loveoverflowcom/vink/pull/1037) |
| 2 · Fixture, EXPLAIN, baseline, CHOICE-01 | [#1026](https://github.com/loveoverflowcom/vink/issues/1026) | Lane test PostgreSQL của App | `IMPLEMENTED` ở lane test: fixture ba cỡ, EXPLAIN, chi phí ghi, baseline Product, CHOICE-01 |
| 3 · Luật thuần | [#1027](https://github.com/loveoverflowcom/vink/issues/1027) | `services/vink-app/src/domain/analytics` | `IMPLEMENTED`: kỳ, trạng thái, so sánh, ẩn ô, Top-K |
| 4 · Job + rollup lượt xem | [#1028](https://github.com/loveoverflowcom/vink/issues/1028) | `vink-worker`, `analytics_*` | `IMPLEMENTED`: lượt xem toàn site theo ngày Việt Nam, giữ 90 ngày |
| 5 · Staff API | [#1029](https://github.com/loveoverflowcom/vink/issues/1029) | `vink.staff.analytics.v1`, `http/staff_analytics` | `IMPLEMENTED`: overview Protobuf `no-store`, các khối có trạng thái nguồn riêng; caller là trang Admin của #1030 |
| 6 · Trang Admin | [#1030](https://github.com/loveoverflowcom/vink/issues/1030) | `apps/vink-admin-web/src/system` | `IMPLEMENTED`: `/system/analytics`, lối vào từ Hệ thống; bố cục `DESIGN_PROPOSED` ([LayoutSpec](../moderation/admin-layout-spec.md#layoutspec--hệ-thống--thống-kê-1030)) |
| 7 · Nhóm, xu hướng nội dung | [#1031](https://github.com/loveoverflowcom/vink/issues/1031) | `analytics_*` nhóm và cửa sổ, `http/staff_analytics` | `IMPLEMENTED`: lượt xem theo nhóm chính và chủ đề gốc, tác phẩm mới, tác giả có tác phẩm mới, tác phẩm cũ còn được đọc ([chi tiết](#nhóm-và-xu-hướng-nội-dung-1031)) |
| 8 · Top Thấm, nhận xét | [#1032](https://github.com/loveoverflowcom/vink/issues/1032) | Nguồn `responses`, `analytics_*` phản hồi, `http/staff_analytics/responses.rs` | `IMPLEMENTED`: Top 10 Thấm và nhận xét công khai có tên tác phẩm, kiểm lại vòng đời mỗi lần đọc; nhận xét gốc và phản hồi còn công khai theo kỳ ([chi tiết](#top-thấm-và-nhận-xét-1032)) |
| 9 · Người đóng góp, quay lại | [#1033](https://github.com/loveoverflowcom/vink/issues/1033) | Nguồn `contributors`, trung gian ≤ 35 ngày, `http/staff_analytics/members.rs` | `IMPLEMENTED`: DAU/WAU/MAU DISTINCT, quay lại D1/D7/D30 kèm tử/mẫu, ẩn mẫu dưới 10 người cùng phần làm lộ ([chi tiết](#người-đóng-góp-và-quay-lại-1033)) |
| 10 · Tài khoản mới | [#1034](https://github.com/loveoverflowcom/vink/issues/1034) | RPC Identity, `analytics_account_days` | `IMPLEMENTED` · [Tài khoản mới](#tài-khoản-mới-1034) |
| 11 · Search không kết quả, CHOICE-02 | [#1035](https://github.com/loveoverflowcom/vink/issues/1035) | `list_works`, `analytics_search`, `analytics_search_*`, `http/staff_analytics/search.rs` | `IMPLEMENTED`: mẫu trang đầu có `q` đếm trong bộ nhớ, flush mỗi phút; tỷ lệ kèm tử/mẫu, mẫu bị mất, nhóm từ 20 mẫu; khoảng thiếu phủ → `partial` ([chi tiết](#tìm-kiếm-không-có-kết-quả-1035)) |
| 12 · A/B, E2E, suy giảm | [#1036](https://github.com/loveoverflowcom/vink/issues/1036) | Lane đo, E2E | [Đã đo trên scratch](#kiểm-chứng-r1-1036), chưa kết luận p95 dưới 1 ms |

## Kiểm chứng R1 (#1036)

Đối chứng A `a4382f57af707f06b1c38f188386ef29620d53c6` là cha của #1048 (triển khai #1028).
B `967319bec00c7b3ed9d82bb3eb9c24636f5901cd` gồm #1094 và #1095. Đợt đo [#1096](https://github.com/loveoverflowcom/vink/pull/1096) chỉ đổi
lane E2E và registry. Máy arm64 macOS, Rust 1.100.1, wasm-bindgen 0.2.130, Node 22.15.0,
PostgreSQL 17.11 riêng trên loopback. Không nạp seed ngoài local. Không suy loại tài khoản từ principal.

[#1036](https://github.com/loveoverflowcom/vink/issues/1036) có số đo ngân sách (AC-01), phân phối tải kèm dải nhiễu (AC-02), giới hạn và suy giảm PostgreSQL (AC-03), hành trình cuối (AC-04). Chưa đóng R1 hoặc duyệt VDR.

### Phục hồi khi job bị tắt hoặc bị khóa

Tại `aaf5cc44a14263cb84cbe6cf5c40f26a5f023d2a` ([#1113](https://github.com/loveoverflowcom/vink/pull/1113)),
`cargo xtask verify web --scenario admin-analytics --capture checks` đạt 94 kiểm tra trên
bản dev, Chrome 159, PostgreSQL 17.11 riêng, App, Identity và Worker thật, 16 bài của
3 tác giả trong 11 ngày. Đây là kiểm chức năng. Kết luận p95 vẫn dựa trên A/B release bên dưới.

- Sau khi Admin thấy lượt Thấm từ Product, dừng Worker và mô phỏng ẩn bài bằng SQL trong một
  giao dịch. Khi ứng viên Top vẫn còn trong DB, `/publication` trả 404, `/reader` trả 200
  `no-store` chỉ có trạng thái `hidden` và mã bài. Staff loại bài ngay.
- Khóa bảng Top làm riêng khối đó hết hạn sau 2.021 ms trong một lần đo. Các khối lượt xem và
  đăng ký vẫn có số. Gỡ khóa thì khối Top phục hồi. Cả lúc khóa lẫn lúc tắt job, Product
  đọc, tìm thấy bài công khai khác và lưu nháp theo phiên bản, đọc lại đúng văn bản.
- Sau khi bật lại job, mốc dữ liệu của từng nguồn tiến lên. Bảng Top trong DB, API và Admin
  chỉ còn bài nhận Thấm khi job tắt. Tổng lượt xem khớp nguồn sau khi bỏ bài đã ẩn.
- `cargo xtask verify postgres app --filter analytics` đạt 35 ca, bỏ qua 3 phép đo.
  Kiểm cả kết quả và lỗi Identity đến muộn khi thay lượt. `cargo xtask verify unit app --filter analytics_search`
  đạt 8 ca, bỏ qua 1 phép đo, có thử ghi lại cùng lô khi pool đã đóng.

**Điều kiện đo tải.** Nạp xong 1.000 bài và 90.000 dòng rồi chạy `ANALYZE` trên DB
scratch trước khi đo cả A và B. Lượt dev chưa có bước này tại `c3c59903` hai lần
hết hạn khi tính bù. Với cùng seed trên DB riêng, `EXPLAIN (ANALYZE, BUFFERS, TIMING FALSE)`
cho `RECOMPUTE_SQL` 15 ngày khi chỉ phân tích các bảng lớn cho thấy một triệu vòng
quét CTE `canon`, mất 1.521 ms. Phân tích đủ bảng rồi đo lại mất 7,5 ms. Đây là phép
thử riêng lẻ. Giữ hạn SQL 2 giây và theo dõi thống kê cũ hoặc thiếu khi vận hành.
Các số A/B release đã công bố bên dưới vẫn thuộc hai SHA cũ.

### Đối chiếu Epic #971

| AC | Kết luận | Bằng chứng và giới hạn |
| --- | --- | --- |
| AC-01 | PASS | [Từ điển](metric-dictionary.md), luật kỳ và trạng thái #1027, fixture Staff và bảng ngày trước mốc thu #1030. |
| AC-02 | PASS | `analytics_views`, `analytics_groups` đối chiếu nguồn sau ẩn, công khai lại và đổi revision. Quy tắc chống trùng vẫn thuộc Lượt xem. |
| AC-03 | PASS | `analytics_responses`, `analytics_groups`, kiểm provenance, hòa điểm, rút Thấm, gỡ nhận xét, không đọc SavedWork, kiểm ngưỡng #1027. |
| AC-04 | PASS | `analytics_contributors`, #1094, #1095 và `identity_outage_hides_only_registrations_and_recovery_replaces_the_window`. Ngày quay lại D+n đã chốt trong kỳ, đăng ký lịch sử theo created_at. |
| AC-05 | PASS | #1073 và `analytics_search` kiểm trang đầu, mất mẫu, dữ liệu riêng và số lệnh. |
| AC-06 | PASS trên scratch | `overlapping_failed_and_restarted_passes_converge`, `retention_switch_and_failure_isolation`, replay và TTL người đóng góp. Consumer Ấn tiếp tục xử lý khi job Analytics lỗi khóa và khi tắt job. |
| AC-07 | PASS | `staff_session::analytics`, kiểm ghế hiện tại, Protobuf no-store, bỏ kết quả cũ và kho trình duyệt #1030. |
| AC-08 | PASS | Admin thật ở 390 px, cỡ chữ 200%, bàn phím và nguồn lỗi riêng. Không cấu hình Cloudflare. |
| AC-09 | Đã đo, chưa kết luận p95 | Không tăng byte do mã Analytics, HTTP và SQL trùng. Nhiễu lấn ngưỡng 1 ms. |
| AC-10 | PASS trên scratch | Lô, pool, TTL, timeout, số nguồn và hành vi suy giảm bên dưới. Chưa kiểm chứng trên hạ tầng triển khai. |
| AC-11 | PASS trên scratch | Hành trình Thấm tới Admin, ẩn bài, dừng Worker. Contract #1029, LayoutSpec #1030, SSOT và registry đúng owner. |

### Phương pháp và giới hạn

- Chạy `cargo xtask build spa --release`, `cargo xtask verify web --scenario standalone --release --capture checks` và `cargo xtask verify web --scenario perf-baseline --release` ở A và B. Đo trên loopback với Chrome 158.0.8127.108. Build và perf đạt ở cả hai bản. Standalone A đạt 177 kiểm tra. Standalone B lỗi 3/3 lần ở phép kiểm chip ảnh đại diện thêm từ #1066 (`avatar-picker-smoke.mjs`, `before=true` sau khi đặt scrollLeft về 0). Các bước sau lỗi chưa chạy. Không sửa hoặc bỏ phép kiểm đó. Mỗi bản có database mới, corpus `web-perf-journey.sql` (200 tác phẩm, 1.000 nhận xét, SHA-256 bắt đầu bằng `4ad1c789`).
- Cô lập phần Web bằng diff các commit #1048, #1049, #1065, #1067, #1069, #1070, #1073, #1094 và #1095. Chỉ E2E thay đổi dưới `apps/vink-web`, không đổi packages. Lockfile thêm phụ thuộc cho Admin. `cargo tree --locked -p vink-web --no-default-features --features csr,wasm-split --target wasm32-unknown-unknown -e normal,build --prefix none --format '{p} {f}'` sau khi bỏ đường dẫn local và `sort -u` cùng 271 dòng, SHA-256 `2fb6ef0b18e31e8c9a83539a37c58ebebfd2bc6651ab1ae6e0c1e3336d8db590`. Đóng góp trực tiếp của Analytics là 0 byte theo đầu vào build. Không quy toàn bộ delta A/B cho Analytics, vì giữa hai SHA có cả Auth, Reader, hạ tầng và tách Worker #1091.
- B chạy `cargo xtask verify postgres app` (513 đạt, 25 bỏ qua) và `cargo xtask verify admin` (đạt). `cargo xtask verify web --scenario admin-analytics --release --capture checks` đạt 89 kiểm tra, dùng 16 bài, 3 tác giả, 11 ngày. PUT Thấm qua Product → 1 hàng đã chọn trong `work_endorsements` → Worker mới tạo ứng viên → Admin hiện 1. Dừng Worker, chuyển vòng đời bài sang removed bằng SQL, giữ ứng viên. `/publication` trả 404 và Staff loại bài ngay. Lượt B chưa gọi `/reader` sau khi gỡ. Khóa độc quyền bảng Top làm riêng khối phản hồi trả `read_timeout` sau 2.015–2.022 ms, lượt xem còn số. Khóa bảng ngày gây lỗi job, consumer Ấn vẫn xử lý hết sự kiện. Đẩy lùi watermark 16 phút cho trạng thái cũ, tắt job cho trạng thái đang tắt. Khi tắt, đọc bài khác và ghi Thấm thành công, consumer Ấn xử lý sự kiện mới trong khi watermark giữ nguyên.
- Trên scratch riêng đã nạp `pg_stat_statements` vào template1, chạy lại kịch bản Admin với `ANALYTICS_BENCH=1` thay cho pha có số. A chưa có overview nên dùng pha `admin-system` của lane publication trong bản sao scratch, truyền URL owner cùng kiểu và gọi hàm đo với `baseline=true`. Giữ nguyên mã chạy Product. Đếm câu lệnh top-level của role App trong database App trước và sau từng thao tác cô lập, 1 lần đầu và 5 lần lặp. Không gồm Identity. Dùng cluster riêng với `shared_preload_libraries=pg_stat_statements`, chỉ tạo extension trong template1 của cluster này. Độ trễ là thời gian gọi qua Chrome đến khi giải mã xong, gồm CDP, không dùng thay cho thời gian SQL.

### Ngân sách Product

Manifest CSR split theo đuôi tệp dưới `pkg`. Mỗi hàng ghi tổng byte gốc / gzip 6 / Brotli 11 bằng Node zlib, rồi 16 ký tự đầu SHA-256 của danh sách JSON sắp theo đường dẫn tương đối `[path,sha256,raw,gzip,br]` từng tệp. Bộ nén của xtask cho byte hơi khác, không trộn hai cách tính.

| Loại | A | B |
| --- | --- | --- |
| WASM | 22 tệp · 9.688.957 / 2.786.725 / 2.080.477 · `3b0ebc18093591db` | 21 tệp · 9.766.792 / 2.808.131 / 2.093.363 · `4e1e9356ba0c0910` |
| JS | 6 tệp · 512.250 / 150.486 / 126.956 · `d066c2746cc2bc62` | 6 tệp · 513.965 / 150.702 / 127.118 · `de97e573f0ff8e94` |

CDP `transport` của cả hai bản đạt `MEASURED`. 10 lượt cold mỗi bản có 10 document, 150 bundle và 10 session. 10 lượt warm có 20 request Thấm, 10 tuyển tập, 10 thảo luận, 1 Reader. Trở lại danh sách thêm 10 catalog. Không lỗi, không request Analytics. p95 cold wall A/B là 128,97/129,14 ms, warm từ nhấn tới bài là 37,2/43,7 ms. Với n=10, p95 là max. SQL của A và B trùng từng mẫu, Reader `10,11,11,10,10,10`, tìm `12,12,12,11,11,11`, lưu `14,14,14,14,14,14`.

Tải gồm 1.000 bài, 90.000 hàng ngày, 4 luồng Reader, tìm trang đầu, lưu nháp CAS và Admin. Mỗi lượt có 100 lần gọi liên tiếp mỗi luồng. Bảng lấy trung vị 3 lượt của p50/p95/p99 nearest-rank (ms) và thông lượng gộp, 0 lỗi HTTP trên 9.600 lần gọi. A chưa có job, dùng Admin trạng thái hệ thống trong cả 4 đợt. B tắt job và B đối chứng dùng cùng API đó, hai đợt còn lại đọc overview 7 ngày. Mỗi lượt khởi động lại Worker, bù tồn đọng bằng cách làm trống rollup lượt xem trước khi chạy.

| Đợt | Reader | Tìm | Lưu | Admin | req/s |
| --- | --- | --- | --- | --- | ---: |
| A · đầu | 2,34/2,71/2,88 | 7,21/9,58/10,50 | 2,77/3,33/3,46 | 3,03/3,87/4,22 | 520 |
| B · tắt job | 2,39/3,20/4,99 | 5,64/7,56/8,45 | 3,01/4,00/4,56 | 3,19/4,48/5,17 | 660 |
| A · đợt 2 | 1,95/2,48/2,83 | 7,23/9,18/9,55 | 2,45/3,02/3,50 | 2,76/3,34/3,74 | 539 |
| B · bù | 2,51/3,23/3,51 | 6,37/7,76/8,36 | 3,12/4,04/4,51 | 4,78/9,93/10,56 | 614 |
| A · đợt 3 | 2,10/2,68/2,85 | 6,98/9,02/9,53 | 2,64/3,21/3,40 | 2,94/3,76/4,11 | 548 |
| B · thường | 2,59/3,24/3,96 | 6,31/7,75/7,83 | 3,07/4,07/4,37 | 4,63/10,09/10,90 | 621 |
| A · đợt 4 | 2,25/2,75/3,10 | 7,45/9,18/9,68 | 2,77/3,37/3,59 | 3,15/3,80/4,06 | 522 |
| B · đối chứng job chạy | 2,68/3,31/3,71 | 5,83/7,95/8,89 | 3,21/4,23/4,44 | 3,55/4,96/5,27 | 632 |

**Chưa kết luận mức tăng p95 dưới 1 ms.** Ví dụ lưu nháp khi bù tăng 1,02 ms theo trung vị A/B, dải p95 từng lượt là 2,83–3,15 và 3,91–4,18 ms. Trên riêng B, tắt job dao động 3,55–10,61 ms, bật job cùng API Admin 4,11–4,31 ms. Khác biệt gộp cả Auth, hạ tầng và Worker. Chưa đo tải kéo dài qua nhiều chu kỳ hoặc môi trường triển khai.

### PostgreSQL và Worker

- `analytics_views_measurement --ignored --nocapture` trên binary test PostgreSQL của B, `VINK_ANALYTICS_SIZE=medium VINK_ANALYTICS_RUNS=5`, 10.000 bài, 600 tác giả, checksum `950d3b51678cbfb81582dd85c7840577`. 90 ngày, 6 lô × 15 ngày, 9 cửa sổ. Lần đầu 607,5 ms, lặp p50/p95 595,7/605,3 ms. EXPLAIN ANALYZE BUFFERS hai lô 80,721/78,421 ms, 8.655/8.622 shared hit.
- Cùng fixture tải 1.000 bài, chạy `EXPLAIN (ANALYZE, BUFFERS, COSTS OFF)` trong transaction rollback sau tải. Thời gian ms / shared hit của `RECOMPUTE_SQL` 15 ngày là 8,004/18.378, cửa sổ nội dung 30 ngày 9,671/736, ngày người đóng góp 2,569/18.793, Top ghi 0,051/3 và đọc 0,018/6, ngày nhận xét 0,050/64, đọc tài khoản 0,002/22 và tìm 0,004/2. Top và nhận xét trống, tìm chưa qua nhịp flush, không ngoại suy các plan nhỏ sang tải thật.
- Pool phục vụ tối đa 10 kết nối mỗi tiến trình, chờ 3 s. Staff tối đa 2 lượt đọc đồng thời, chờ 1 s, hạn mỗi khối 3 s. Hạn SQL 2 s, chờ khóa job 100 ms, lease 120 s, retry từ 30 s, chu kỳ 300 s, dọn tối đa 500 hàng mỗi lô lượt xem. TTL 90 ngày cho tổng ngày, 35 ngày cho trung gian người đóng góp, kiểm biên bằng test PostgreSQL. Khi tắt, 0 ngày rollup, bảng Analytics và index chiếm 204.800 byte. Sau 9 lượt bật, 1.228.800 byte trước khi thu hồi vùng trống. Mỗi lượt có đủ 90 ngày và khớp 539.990 lượt xem nguồn. Tuổi watermark khi lấy mẫu cuối tải 0,611–0,663 s. Chưa đo độ trễ tối đa của lịch 5 phút. Một lần chạy lại có thêm quan sát pg_stat_activity mỗi 50 ms ghi tối đa 12 kết nối của role runtime trong DB App (gộp App và Worker), 4 active, 2 active có câu lệnh chứa analytics_.

## Lựa chọn kỹ thuật

| ID | Trạng thái | Căn cứ để chốt |
| --- | --- | --- |
| CHOICE-01 · nguồn lượt xem | `DESIGN_PROPOSED` A | [Số đo #1026](#choice-01--nguồn-lượt-xem): tính lại giá trị tuyệt đối theo ngày từ `work_view_days`, không thêm index. Index `(day)` không giảm đáng kể các truy vấn của job mà tăng WAL của lệnh chèn; khóa bẩn từ `work_view_receipts` vẫn phải đối soát bằng A và không phục hồi được sau 24 giờ. |
| CHOICE-02 · bộ đếm Search | `DESIGN_PROPOSED` A | [Số đo #1035](#choice-02--bộ-đếm-search): cả hai cách tốn vài micro giây mỗi lần tìm ở tải có nhịp; khi consumer dừng, B bỏ mọi mẫu sau 1.024, A vẫn đếm đủ trong giới hạn khóa. |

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

Đây là mốc lịch sử của #1026. Phép A/B #1036 dùng cha trực tiếp của #1048. Điều kiện đo:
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
| SQL Product | 0 câu thêm mỗi lần đọc, ghi hay tìm (ANL-12) | Xem [số đo #1036](#ngân-sách-product) trên hai SHA |
| Độ trễ Product | Tăng p95 dưới 1 ms (ANL-12) | Harness 10 mẫu không phân giải được 1 ms: ghi "chưa kết luận", trừ khi có phép đo nhiều mẫu hơn |
| Job | Mỗi statement dưới `statement_timeout` 2 s ở `large`; chunk ≤ 30 ngày | `EXPLAIN` và thời gian lượt chạy của #1028 |

## Job và rollup lượt xem (#1028)

Migration [`20261228000000_analytics_views.sql`](../../../services/vink-app/migrations/20261228000000_analytics_views.sql) thêm hai bảng do migrator App sở hữu:
- `analytics_source_state`: một hàng cho mỗi nguồn, gồm `coverage_from`, `watermark`, loại lỗi hữu hạn (`timeout`, `lock`, `storage`), `disabled_at` và lease.
- `analytics_view_days`: một hàng cho mỗi ngày Việt Nam, gồm lượt xem, số tác phẩm và số tác giả đóng góp (input của luật công bố #1027, không hiển thị trực tiếp), cùng `computed_at`.

Không có cột nào theo tác phẩm, tác giả hay người đọc. Product không đọc hai bảng này. Rollback: [`migrations-rollback/20261228000000_analytics_views.down.sql`](../../../services/vink-app/migrations-rollback/20261228000000_analytics_views.down.sql), chỉ là dữ liệu dẫn xuất; lượt chạy sau của worker mới dựng lại từ nguồn.

[`persistence::analytics::pass`](../../../services/vink-app/src/persistence/analytics.rs) chạy theo CHOICE-01 A:
1. **Nhận lease 2 phút.** Worker thứ hai thấy lease còn hạn thì bỏ lượt, không chạy chồng. Lease tự hết hạn nếu worker chết. Lượt đọc đồng hồ database làm watermark và đọc `work_view_counting.started_at` làm `coverage_from`.
2. **Tính lại từng chunk.** Cửa sổ giữ lại (≤ 90 ngày, không trước ngày bắt đầu đếm) được tính lại, ngày mới nhất trước, mỗi chunk 15 ngày (30 ngày tới #1031) trong một transaction ngắn:
   - `statement_timeout` 2 s, `lock_timeout` 100 ms, không JIT (#1031);
   - plan riêng cho từng chunk (`force_custom_plan`): plan chung sau năm lần prepare làm lượt `large` chậm từ 1,0 s lên 1,6 s;
   - mỗi ngày nhận giá trị tuyệt đối từ bài thành viên qua `readable_work_publications` tại snapshot của câu lệnh, kể cả ngày bằng 0;
   - snapshot cũ hơn không ghi đè hàng mới hơn (`computed_at`);
   - giữa các chunk, worker nhường luồng.
3. **Transaction cuối:**
   - xóa tối đa 500 hàng của các ngày quá 90 ngày;
   - ghi `coverage_from`;
   - đẩy `watermark` lên thời điểm bắt đầu lượt;
   - xóa lỗi và trả lease.

Lượt lỗi rollback transaction đang mở và giữ watermark cũ. Chỉ lượt còn giữ lease mới ghi loại lỗi, không ghi thông điệp. Log chỉ có số đếm, thời gian và loại lỗi; không có ID, nội dung hay SQL.

**Khác chữ của issue.** Issue yêu cầu bucket, checkpoint và độ phủ trong cùng transaction. Ở đây checkpoint của từng ngày (`computed_at`) ghi cùng transaction với bucket của nó, còn watermark của nguồn chỉ tiến sau khi mọi chunk đã commit. Hệ quả:
- một chunk rollback không để lại checkpoint;
- một ngày đã commit luôn là giá trị trọn vẹn tại snapshot của nó;
- watermark là cận dưới cho cả khối.

Cách này giữ mỗi transaction dưới nửa giây ở `large`, thay vì một transaction 1 s cho cả 90 ngày.

**Vận hành.**
- `VINK_WORKER_ANALYTICS=enabled|disabled`, mặc định `enabled`, giống `VINK_WORKER_REPUTATION`.
- Nhịp 5 phút. Lượt lỗi thử lại sau 30 s, gấp đôi mỗi lần, tối đa bằng nhịp.
- `disabled` ghi `disabled_at` và thu hồi lease của mọi nguồn trong cùng lệnh. Product và các job khác chạy như cũ.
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
- Bảng nhóm và Top chỉ có `Status` ở lát này; #1031 thêm hàng nhóm (`GroupRow`), #1032 thêm Top (thêm field là thay đổi không phá wire).
- Traffic chỉ có `dashboard_url` tùy chọn: không có số nên không có trạng thái số; có hay vắng chính là trạng thái cấu hình. Server không gọi URL đó và không giữ token.

**Khối lượt xem.** Một transaction `READ ONLY, REPEATABLE READ` với `statement_timeout` 2 s đọc `analytics_source_state` và các hàng `analytics_view_days` từ đầu kỳ so sánh tới cuối kỳ (60 ngày cho kỳ 30 ngày, trong 90 ngày giữ lại), nên hàng và watermark dùng để xét chúng cùng một snapshot. Không đọc bảng owner nào.
- Nguồn: `disabled_at` khác NULL → `disabled` (`job_disabled`). Lỗi đã ghi mà chưa từng có watermark → `unavailable` (`source_*`). Còn lại `reading::assess` quyết định `observed`/`partial`/`stale`/`not_collected` theo `coverage_from`, watermark và `STALE_AFTER`.
- Mỗi ngày của kỳ được xét như một kỳ riêng. Ngày nguồn nói đã phủ mà không có hàng là mâu thuẫn: cả khối `unavailable` (`inconsistent`), không công bố gì.
- **Công bố.** Rollup chỉ có số tác phẩm/tác giả phân biệt theo ngày. Tổng kỳ được xét bằng max theo ngày, là cận dưới của số phân biệt trong kỳ (hợp không nhỏ hơn phần nào), nên chỉ có thể ẩn thừa, không lộ. Các ngày là phân hoạch của tổng và đi qua `disclose_views(total, days)`. Chuỗi ngày là tất cả hoặc không: chỉ hiện khi không ngày nào phải ẩn, ngược lại chỉ công bố tổng. Lý do: cùng một ngày thuộc cả kỳ 7 và 30 ngày tại cùng đồng hồ request; nếu mỗi kỳ tự chọn ngày ẩn bổ sung, một ngày bị ẩn cạnh ngày nhỏ ở response này có thể hiện ở response kia, và ngày nhỏ suy ra được từ tổng (test `a_small_day_stays_hidden_in_every_period_that_contains_it`). Kỳ so sánh bị ẩn khi tổng của nó không qua ANL-03, và khi đó không công bố chênh lệch.
- **Giới hạn còn lại (chưa giải ở lát này).** Tổng của các kỳ trượt công bố vào những ngày khác nhau, và số “Hôm nay”, vẫn khác nhau đúng bằng từng ngày: ghép response theo thời gian có thể suy ra lượt xem của một ngày dưới ngưỡng. Đây là giới hạn của kỳ ANL-02 trước ANL-03 ở mức toàn site, chỉ đáng kể khi cả site có dưới 5 tác phẩm hoặc 3 tác giả được đọc trong một ngày. Cần chủ sản phẩm chọn (chấp nhận ở mức toàn site, hay ẩn cả tổng khi kỳ chứa ngày nhỏ) khi duyệt VDR-ADMIN-ANALYTICS; #1031 gặp cùng câu hỏi ở mức nhóm ([phương án](#nhóm-và-xu-hướng-nội-dung-1031)).
- Hệ quả của ANL-03: 0 lượt xem thật luôn dưới ngưỡng 5 tác phẩm/3 tác giả, nên hiện là `suppressed`, không phải `observed` 0. Wire vẫn phân biệt: `value` 0 chỉ có khi trạng thái cho hiện số (test `zero_is_a_value_and_a_missing_number_is_not`).

**Giới hạn đọc và cờ server.**
- ≤ 2 connection: `StaffAnalytics` trong `AppState` giữ một `tokio::sync::Semaphore` 2 permit trên pool hiện có của App; mỗi lần đọc một khối giữ một permit và một connection, không mở pool hay connection mới. Chờ permit quá 1 s → `unavailable` (`read_capacity`); cả lần đọc (lấy connection, câu lệnh, commit) quá 3 s hoặc `statement_timeout` → `read_timeout`; lỗi DB khác → `read_failed`. Log chỉ ghi khối và loại lý do.
- `VINK_STAFF_ANALYTICS=enabled|disabled` (mặc định `enabled`): `disabled` trả mọi số là `disabled` (`serving_disabled`) và không đọc DB; đây là cờ ngừng phục vụ số đã cũ hay sai mà không cần tắt job. `VINK_STAFF_ANALYTICS_TRAFFIC_URL`: https, không userinfo, ≤ 512 byte; sai thì `vink-app serve` không khởi động, thông báo lỗi không nhắc lại URL.

**Test.**

| Test | Kiểm |
| --- | --- |
| `http::staff_analytics::tests` (unit) | Allowlist kỳ; fixture JSON/`.pb` cùng một giá trị; `observed` với chênh lệch tử/mẫu; ngày nhỏ ẩn cả chuỗi ngày ở mọi kỳ chứa nó; kỳ dưới ngưỡng bị ẩn kèm chênh lệch; `partial`, `not_collected`, `stale` có lý do; nguồn lỗi, job tắt, tắt phục vụ, timeout, hết permit, mâu thuẫn → không giá trị và chỉ đổi khối lượt xem; hôm nay không so; số đăng ký có so sánh riêng |
| `staff_session::analytics` (PostgreSQL) | Guest, phiên Product, moderator không ghế, Staff không ghế bị từ chối; Admin nhận JSON và Protobuf `no-store`; thu hồi ghế rồi đọc lại bị từ chối; kỳ sai, tham số drill-down/export → 422, không có route export; JSON và byte Protobuf khớp fixture; số của rollup do `persistence::analytics::pass` dựng từ fixture `small` của #1026 (7 và 30 ngày, chênh lệch, hôm nay); trạng thái trên PG thật: chưa chạy, lỗi trước watermark, job tắt, watermark cũ, phủ một phần, tắt phục vụ không đọc DB, bảng hỏng, hết permit, khóa quá `statement_timeout` |
| `api_only_staff_methods_admit_one_purpose_and_retire_platform_aliases` | Route mới trong inventory quyền Staff: wrong origin, Bearer, sai purpose, Identity lỗi, cookie trộn, không ghế; không có alias Product |
| `config::tests::staff_analytics_*`, Admin `receives_the_staff_analytics_overview` | Parse cờ và URL; Admin giải mã fixture `.pb` của provider |

## Trang Admin (#1030)

Route `/system/analytics` của `apps/vink-admin-web`, vào từ thẻ “Thống kê” trên trang Hệ thống; không có mục
điều hướng cấp một mới. Bố cục theo [LayoutSpec Thống kê](../moderation/admin-layout-spec.md#layoutspec--hệ-thống--thống-kê-1030)
(r2, mock được duyệt 01/01/2027; biểu đồ trong mock chưa làm). Trang chỉ đọc `GET /api/v1/staff/analytics/overview`
qua binding sinh `vink.staff.analytics.v1` (Protobuf, JSON khi rollback codec), không thêm nguồn số nào.

**Mã.**
- [`api/analytics.rs`](../../../apps/vink-admin-web/src/api/analytics.rs): mô hình của trang. Giá trị chỉ đọc được
  qua `Count::shown`/`Rate::shown`, trả số khi trạng thái là `observed`, `partial` hay `stale`; số wire gửi kèm
  trạng thái khác bị bỏ. Trạng thái, lý do hay so sánh vắng hoặc chưa biết thành `Unknown`, không thành 0.
  Kỳ `unspecified` làm cả response hỏng. Liên kết traffic chỉ hiện khi là URL `https://` không khoảng trắng.
- [`system/analytics.rs`](../../../apps/vink-admin-web/src/system/analytics.rs): chữ của từng trạng thái, lý do
  và so sánh; ba tab; `BlockNotes` gộp mốc chung của khối; `SwitchedOff` gộp lý do tắt; giờ Việt Nam; phần trăm; dòng kỳ; `Reader` giữ kỳ đang chọn, overview đang hiện và vé đọc mới nhất.
- [`system/analytics_page.rs`](../../../apps/vink-admin-web/src/system/analytics_page.rs): trang, khối, ô số, bảng ngày.

**Lựa chọn kỹ thuật (`open_technical` của #1030).**
- Ba tab (Tác phẩm, Cộng đồng, Tìm kiếm), mỗi tab một cột khối. Ba tab chung một response của kỳ: đổi tab không gọi
  API, và chỉ khối của tab đang chọn có trong DOM. Tab sống trong trang như kỳ, không vào URL.
- Mốc cập nhật chung của khối ghi một lần ở đầu khối; số nào khác mốc, cũ hay có lý do riêng thì tự ghi. Mọi số
  của một tab cùng `disabled` một lý do thì một thông báo thay các khối; cả ba tab như vậy thì bỏ hàng tab.
- Kỳ sống trong trang, mặc định 7 ngày. Không đưa vào URL, không ghi browser storage; mở lại trang thì về 7 ngày.
- Chuỗi ngày là bảng (Ngày | Lượt xem) trong mục mở, mở sẵn khi có từ 7 ngày trở xuống; chưa có biểu đồ. Khi không ngày nào có số và mọi ngày cùng một trạng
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
| `system::analytics::tests` (unit Admin) | Giờ Việt Nam bất kể múi giờ máy; làm tròn phần trăm; mọi trạng thái không có số là chữ, 0 thật là “0 lượt xem”; câu so sánh chỉ cạnh số; ghi chú phủ nửa mở, mốc cập nhật, lý do; mốc chung nói một lần mà không mất mốc khác; chỉ gộp “đang tắt” khi mọi số cùng lý do; fixture đọc như LayoutSpec; vé đọc bỏ response muộn của kỳ hay phiên cũ |
| `cargo xtask verify web --scenario admin-analytics` (Chrome, opt-in) | Pha `admin-analytics`: App, Identity, `vink-worker` và PostgreSQL scratch thật. Gieo 16 tác phẩm của 3 thành viên và một bài bot, lượt xem từng ngày từ mốc đếm 10 ngày trước. Lượt đầu của worker thất bại vì khóa thật (`unavailable`, `source_lock`); lượt sau dựng rollup. So số trên trang với response và với tổng SQL trên `work_view_days`: 7 ngày `observed` với bảng 7 ngày, 30 ngày `partial` với ngày `not_collected`, hôm nay tạm tính. Response 7 ngày về sau khi đã chọn 30 ngày bị bỏ; bàn phím từ Hệ thống ở 390 px, chữ 200%; không cuộn ngang ở 320/390/834/1440 px; lượt lỗi sau đó giữ số (còn mới nên không kèm lý do); watermark quá 15 phút thì 7 ngày là `stale`, “Số cũ, cập nhật lúc …” kèm lý do `source_lock`, các khối khác không đổi; job tắt (`job_disabled`); storage rỗng; đăng xuất và mất ghế khi đang đọc không để lại số. Pha `admin-analytics-off`: `VINK_STAFF_ANALYTICS=disabled` và một URL traffic https: mọi kỳ là một thông báo tắt (`serving_disabled`), không số và không tab, liên kết mở tab mới với `rel="noopener noreferrer"` |

## Nhóm và xu hướng nội dung (#1031)

Migration [`20261229000000_analytics_groups.sql`](../../../services/vink-app/migrations/20261229000000_analytics_groups.sql)
chỉ thêm (rollback: [`.down.sql`](../../../services/vink-app/migrations-rollback/20261229000000_analytics_groups.down.sql),
dữ liệu dẫn xuất):
- view `analytics_work_classes`: phân loại công khai của mọi tác phẩm đọc được tại snapshot của câu lệnh, như Khám phá chiếu
  (`classify_sources`, tập AI rỗng tới #739). Chỉ job đọc; không lưu gì.
- `analytics_view_group_days(day, facet, tag_id, views, works, authors)`: lượt xem theo nhóm chính (`facet = 'form'`,
  `tag_id` NULL là “Chưa phân loại”) và theo chủ đề gốc (`'theme'`) của một ngày Việt Nam.
- `analytics_view_atom_days(day, form_id, themes, …)`: “nguyên tử” của một ngày, tức các tác phẩm cùng nhóm chính và cùng
  đúng một tập chủ đề gốc. Chỉ dùng để chống suy ngược, không hiển thị.
- `analytics_content_windows(last_day, days, …)`: số của một cửa sổ ngày trọn (1, 7 hoặc 30 ngày), gồm tác phẩm mới, tác giả
  có tác phẩm mới, tác phẩm bị loại vì mốc không chính xác, tác phẩm cũ còn được đọc và tổng tác phẩm được đọc.

Cột uuid duy nhất là tag của catalog; không cột nào định danh tác phẩm, tác giả hay người đọc, không khóa ngoại tới bảng
owner (test `views_rollup_matches_the_source` kiểm cả bảng mới).

**Lựa chọn kỹ thuật (`open_technical` của #1031).**
- **Một nhóm chính.** Snapshot metadata giữ `form` ở slot 0 và khóa chính `(snapshot_id, slot)` cho phép tối đa một, nên
  không cần quy tắc chọn giữa nhiều `form`. Tag đó đi theo chuỗi gộp tới tag cuối; tag cuối phải `active` và đúng facet,
  nếu không tác phẩm là “Chưa phân loại”. Phân loại của revision đang công khai áp cho mọi ngày (ANL-05: phân loại lại áp
  lên cả lịch sử).
- **Chủ đề gốc.** Các root tác giả chọn (slot 1..3) qua chuỗi gộp, hợp với root cha của các chủ đề con Admin thêm trên
  revision (thêm trừ loại, theo identity sau gộp). Chủ đề con tính một lần dưới root của nó (ANL-M-03).
- **Khóa và hình rollup.** Hàng site, nhóm và nguyên tử của một chunk ghi trong **một** câu lệnh (CTE ghi dữ liệu), nên
  cùng snapshot và các nhóm chính của một ngày cộng lại đúng bằng hàng site của ngày đó. Trước câu lệnh, chunk xóa hàng
  nhóm và nguyên tử của các ngày đó; nhóm mất hết lượt không để lại hàng. Phép đọc Staff kiểm lại tổng: nhóm không khớp
  site (ví dụ ngay sau nâng cấp, trước lượt đầu của job mới) thì hai bảng là `unavailable` (`inconsistent`), số site giữ
  nguyên.
- **Số phân biệt theo cửa sổ.** Số tác phẩm/tác giả phân biệt không cộng được qua ngày, nên tác phẩm mới, tác giả có tác
  phẩm mới và tác phẩm cũ được đọc lưu theo cửa sổ, không theo ngày. Mỗi lượt tính các cửa sổ một request có thể hỏi tới
  lượt sau: 7 và 30 ngày kết thúc hôm qua và hôm nay (qua nửa đêm), kỳ so sánh của chúng và hôm nay tính tới lúc chạy.
  Mỗi cửa sổ một transaction ngắn với cùng giới hạn của chunk. Cửa sổ không có hàng là `unavailable` (`not_computed`),
  không phải 0. Cửa sổ cũ hơn lượt chạy bị dọn ở transaction cuối.
- **Mốc của ANL-M-06.** `exact` theo `first_published_at`; `legacy` theo `legacy_published_at`, đúng đề xuất còn chờ
  review của [từ điển](metric-dictionary.md#anl-m-06--bài-cũ-còn-được-quan-tâm). Lần công khai đầu phải ≤ đầu kỳ − 90 ngày.
  `unknown` và tác phẩm không có hàng không bao giờ là “cũ”. Độ phủ của ANL-M-04: `unknown` cộng `legacy` có mốc con trỏ
  từ đầu kỳ trở đi (lần công khai đầu thật có thể nằm trong kỳ). Mốc con trỏ trước kỳ thì chứng minh được là không mới.

**Công bố (ANL-03).** Số kỳ của một nhóm là tổng lượt và max số tác phẩm/tác giả theo ngày (cận dưới, như tổng site).
- *Nhóm chính* là phân hoạch của tổng site, đi qua `disclose_views`. Nhóm ẩn không có hàng. Các nhóm ẩn gộp thành một hàng
  `hidden` bằng tổng trừ các hàng hiện; luật chỉ ẩn tập mà phần còn lại an toàn để lộ. Tổng bị ẩn thì cả hai bảng ẩn.
- *Chủ đề* chồng nhau, nên không có tỷ trọng và không có hàng `hidden`. `disclose_overlapping` (luật thuần mới) xét lớp của
  từng nguyên tử: nhóm chính của nó nếu nhóm đó hiện, ngược lại là “phần ẩn”. Với tập chủ đề định hiện, mỗi lớp chia theo
  đúng tập chủ đề hiện mà tác phẩm mang. Mọi số suy ra được từ tổng, các nhóm hiện và các chủ đề hiện (bằng cộng, trừ,
  giao) đều là tổng của các ô thô đó, và mỗi ô thô phải qua ngưỡng: tác phẩm cộng, tác giả lấy max. Còn ô thô nào dưới
  ngưỡng thì rút chủ đề ít lượt nhất (hòa theo khóa) và xét lại. Property test kiểm rằng mọi tổ hợp số đã công bố không
  khoanh được tập dưới ngưỡng.
- *So sánh nhóm* chỉ khi nhóm hiện ở cả hai kỳ. Chênh lệch cùng số hiện tại cho lại số kỳ trước, nên kỳ trước được xét bằng
  đúng luật đó; công bố ít nhóm hơn từ một phân hoạch an toàn vẫn an toàn. Hàng `hidden` không có chênh lệch.
- *Tác phẩm mới/tác giả có tác phẩm mới* là số toàn site không định danh (từ điển ANL-M-04/05): không ẩn. Độ phủ không có
  chênh lệch.
- *Tác phẩm cũ còn được đọc* là một phần của tổng tác phẩm được đọc trong cửa sổ: tập cũ và phần còn lại là phân hoạch hai
  nhóm, qua `disclose_views`; số cũ chỉ hiện khi cả hai phần qua ngưỡng. Không có tác phẩm cũ nào được đọc là giá trị 0
  khi tổng qua ngưỡng.

**Rủi ro còn lại, chờ chủ sản phẩm (không quyết ở lát này).**
- *Kỳ trượt ở mức nhóm.* Như giới hạn toàn site của #1029: hai response của cùng một nhóm ở hai ngày liền nhau khác nhau
  đúng bằng một ngày ra và một ngày vào. Ghép response theo thời gian có thể suy ra lượt xem một ngày của một nhóm dưới
  ngưỡng. Ở mức nhóm, rủi ro lớn hơn vì nhóm nhỏ hơn site. Các phương án:
  - A. Chấp nhận: số kỳ là đơn vị công bố, Staff là Admin có ghế, không xuất dữ liệu, không drill-down.
  - B. Ẩn cả nhóm trong mọi kỳ chứa một ngày mà nhóm có lượt nhưng dưới ngưỡng; bảng thưa hơn ở site nhỏ.
  - C. Công bố bảng nhóm chỉ cho kỳ lịch cố định (tuần, tháng) thay vì kỳ trượt; đổi ANL-02 và UX bộ chọn kỳ.
  - D. Làm tròn hoặc thêm nhiễu cho số nhóm; đổi “số thật” của từ điển.
- *Giao giữa bảng.* “Tác phẩm cũ còn được đọc” là phân hoạch khác của cùng tổng lượt xem. Hiện lý thuyết tồn tại giao của
  một nhóm chính với tập cũ nằm dưới ngưỡng, nhưng không có số nào công bố giao đó trực tiếp, và lượt xem của tập cũ tính
  theo cửa sổ, không theo nhóm. Nếu R2 thêm “cũ theo nhóm”, giao này phải đi qua `disclose_overlapping`.

**Số đo** (fixture #1026, PostgreSQL 17.11, binary debug, `analytics_views_measurement`, 20 lần lặp). Mỗi lượt gồm
90 ngày, 6 chunk 15 ngày và 9 cửa sổ. Thời gian câu lệnh lấy từ `EXPLAIN (ANALYZE, BUFFERS)` nên cao hơn khi chạy thật:

| Cỡ | Lượt đầu (ms) | Lặp lại p50 / p95 (ms) | Chunk mới nhất / cũ nhất (ms) | Cửa sổ 1 / 7 / 30 ngày (ms) |
| --- | ---: | ---: | ---: | ---: |
| `small` | 521,7 | 426,1 / 499,2 | 38,7 / 35,8 | 5,9 / 7,2 / 9,2 |
| `medium` | 1.956,6 | 1.838,5 / 1.963,7 | 227,4 / 223,2 | 39,0 / 51,5 / 63,9 |
| `large` | 9.209,2 | 9.043,8 / 9.343,5 | 1.293,0 / 1.184,2 | 226,2 / 295,0 / 350,9 |

- **Cùng máy, trước #1031.** Câu lệnh chỉ có hàng site của #1028 mất khoảng 90 ms cho 30 ngày ở `medium`, ngang bảng
  #1028 (80 ms). Một lượt `medium` vì vậy tăng từ khoảng 0,18 s lên 1,8 s. Lượt chạy nền 5 phút một lần, giữ lease
  2 phút; độ trễ watermark ở `large` là một nhịp cộng 9,3 s, vẫn dưới ngưỡng tươi 15 phút.
- **JIT.** PostgreSQL bật JIT mặc định. Câu lệnh gộp vượt `jit_above_cost`, và biên dịch LLVM mất khoảng 2 s ở `medium`
  cho một câu chạy 0,3 s. Mọi transaction của job đặt `jit = off`.
- **Chunk 15 ngày.** Không có EXPLAIN, ở `large` câu lệnh gồm khoảng 0,35 s phân loại mọi tác phẩm đọc được, cộng khoảng
  50 ms mỗi ngày: 30 ngày mất 1,87 s, sát `statement_timeout` 2 s; 15 ngày mất 1,11 s; 10 ngày mất 0,86 s. Chọn 15 ngày,
  vẫn trong đề xuất “chunk ≤ 30 ngày”.
- **Khóa nguyên tử.** Nhóm theo mảng `uuid[]` của chủ đề phải sort cả khoảng ngày ra đĩa. Câu lệnh đánh số từng lớp
  (`dense_rank` trên vài chục nghìn tác phẩm), nhóm theo số đó rồi nối lại `form_id`/`themes`. Cách này nhanh hơn 20%
  ở `medium`. Đếm tác giả phân biệt dùng hai tầng hash aggregate (theo tác giả trước), không dùng `count(DISTINCT)`.
- Tăng `work_mem` lên 16–64 MB không đổi thời gian ở `medium` và `large` (dưới 5%), nên không thêm.

**Test.**

| Test | Kiểm |
| --- | --- |
| `domain::analytics::tests` (unit, property) | `Window`: ngày trọn, kỳ trước, mốc 90 ngày; `disclose_overlapping`: chủ đề mà hiệu với tổng khoanh ít tác phẩm bị rút, input mâu thuẫn bị từ chối; property: không tổ hợp số công bố nào khoanh được tập dưới ngưỡng |
| `http::staff_analytics::tests` (unit) | Nhóm chính và hàng `hidden` cộng lại đúng tổng, nhóm nhỏ ẩn cùng nhóm kế; chủ đề bị rút khi cô lập phần ẩn; nhóm ẩn ở kỳ trước không so; một nhóm bằng tổng; nhóm mâu thuẫn hay thiếu nhãn → `unavailable`; bảng theo trạng thái site, hôm nay không so; tác phẩm mới, tác phẩm cũ, độ phủ; tác phẩm cũ ẩn khi một phần nhỏ, 0 là giá trị; cửa sổ chưa tính → `not_computed`; khối độc lập |
| `analytics_groups` (PostgreSQL) | AC-01: view phân loại khớp phép chiếu của Khám phá (`classify_sources` trên cây catalog, đọc snapshot và override bằng SQL thường) trên corpus `small` có chủ đề con Admin; nhóm, chủ đề, nguyên tử khớp oracle Rust; nhóm chính và nguyên tử cộng đúng hàng site từng ngày. AC-04: gộp chủ đề, ngừng dùng `form`, đổi revision, rút tác phẩm → lượt sau hội tụ, nhóm cũ không còn hàng. AC-03: mọi cửa sổ khớp oracle trên `work_first_publications`, `legacy`/`unknown` không bao giờ là mới, cửa sổ chưa tính vắng. Rollback/áp lại migration trên dữ liệu có sẵn |
| Admin `api::analytics::tests`, `system::analytics::tests` | Giải mã hàng nhóm, loại hàng lạ thành `Unknown`; nhãn, tỷ trọng, dấu số cũ/thiếu một phần; dòng độ phủ |
| `cargo xtask verify web --scenario admin-analytics` | Bảng nhóm chính và chủ đề, dòng độ phủ khớp tổng SQL; không cuộn ngang ở 390 px và chữ 200% |

## Top Thấm và nhận xét (#1032)

Migration [`20261230000000_analytics_responses.sql`](../../../services/vink-app/migrations/20261230000000_analytics_responses.sql)
chỉ thêm (rollback: [`.down.sql`](../../../services/vink-app/migrations-rollback/20261230000000_analytics_responses.down.sql),
dữ liệu dẫn xuất):
- nguồn `responses` trong `analytics_source_state`, với lease, watermark, lỗi và `disabled_at` riêng: lỗi của nguồn này
  không làm số lượt xem cũ đi, và ngược lại;
- `analytics_comment_days(day, roots, replies)`: nhận xét gốc và phản hồi của thành viên đang công khai (đã duyệt, không bị gỡ, như
  `AUTHOR_METRICS_SQL` của trang tác phẩm) trên tác phẩm đọc được, theo ngày Việt Nam tạo; ngày không có nhận xét là hàng 0;
- `analytics_top_works(board, rank, work_id, revision_id, value, roots, replies)`: tối đa K = 50 ứng viên mỗi bảng.

[`persistence::analytics::responses::pass`](../../../services/vink-app/src/persistence/analytics/responses.rs) chạy sau
lượt lượt xem trong cùng nhịp của `vink-worker`:
1. nhận lease `responses`, đọc đồng hồ database làm watermark;
2. tính lại mọi ngày giữ lại (90 ngày), ngày mới nhất trước, mỗi transaction 30 ngày;
3. một transaction thay cả hai bảng ứng viên bằng **một** câu lệnh (một snapshot): Thấm `selected` trên revision mà
   `analytics_member_publications` trỏ tới và nhận xét công khai dưới bài thành viên. Xếp giảm dần, hòa theo WorkId.
4. transaction cuối dọn ngày quá 90 ngày, ghi `coverage_from` = đầu ngày giữ lại cũ nhất (owner giữ nhận xét không giới hạn
   nên mọi ngày giữ lại đều đủ), đẩy watermark, trả lease.

**Đường đọc.** `read_responses` đọc trạng thái nguồn, các ngày của kỳ và kỳ so sánh, và mọi ứng viên trong một transaction
`READ ONLY, REPEATABLE READ`. Mỗi ứng viên đi qua `analytics_member_publications` (bài bot, tác phẩm bị ẩn, rút, xóa, hay tác giả đã xóa
tài khoản đều rơi ra) và, với Thấm, phải còn đúng revision đã đếm; ứng viên còn lại lấy tiêu đề của revision công khai hiện
hành. Một câu lệnh trên tối đa 2·K hàng, không N+1, không gom lịch sử. Handler xếp lại bằng `top::rank` và lấy 10.

**Lựa chọn kỹ thuật (`open_technical` của #1032).**
- **Nguồn riêng thay vì gộp vào lượt lượt xem.** Lượt xem, nhận xét và Thấm là ba owner khác nhau; gộp vào nguồn `views`
  thì một lỗi ở bảng Top làm cả khối lượt xem thành `stale`. Worker chạy hai lượt nối tiếp; lượt lỗi của nguồn nào ghi lỗi
  vào hàng của nguồn đó, và vòng lặp thử lại sớm nếu một trong hai lỗi.
- **Bảng Top là số hiện tại.** Trạng thái theo `reading::assess_current` (watermark tươi → `observed`, quá 15 phút → `stale`,
  chưa có lượt nào → `not_collected`), giống nhau ở mọi kỳ, không có `change` (từ điển ANL-M-07/08: “Không so”).
- **Giá trị theo watermark, vòng đời theo lần đọc.** Số Thấm và nhận xét của một ứng viên là số tại lượt chạy; lần đọc không
  đếm lại (issue: kiểm lại hẹp quyền đọc và tác giả). Riêng Thấm còn so revision: đổi bản công khai làm ứng viên rơi ra ngay,
  vì số đã đếm thuộc revision không còn công khai (từ điển: “Loại trừ: Thấm trên revision không còn công khai”).
- **Thiếu dòng.** Mọi tác phẩm ngoài danh sách xếp sau mọi ứng viên tại lượt chạy, nên bảng đúng khi job giữ ít hơn K ứng
  viên hoặc còn ít nhất 10 ứng viên đủ điều kiện (`top::exact`). Ngược lại bảng là `partial` không có khoảng phủ (trạng thái
  miền `Status::Incomplete`), vẫn hiện các dòng còn lại; Admin ghi “Có thể thiếu dòng cho tới lượt tính kế tiếp.”
- **Định danh.** `analytics_top_works` là bảng `analytics_*` duy nhất có WorkId, vì bảng Top định danh tác phẩm theo thiết kế
  (ANL-M-07/08). Không cột nào về tác giả, người Thấm, người viết nhận xét hay lượt xem; test `views_rollup_matches_the_source`
  liệt kê ngoại lệ này. Hàng không bao giờ được tin khi đọc, nên replay hàng cũ không phục hồi tác phẩm đã rời.
- **Nhận xét trong kỳ** là số toàn site không định danh (ANL-M-09): không ẩn; so sánh theo luật chung. Phản hồi có gốc đã bị
  gỡ vẫn đếm, như trang tác phẩm đếm.

**Test.**

| Test | Kiểm |
| --- | --- |
| `domain::analytics::tests` (unit) | `assess_current`; `top::exact` |
| `http::staff_analytics::tests` (unit) | Xếp theo giá trị rồi WorkId, bỏ ứng viên đã rời, đánh lại hạng; bảng giống nhau ở mọi kỳ, không so; danh sách rỗng là `observed`; ứng viên cạn → `partial` không khoảng phủ; hàng Top chỉ có sáu field (AC-04, DTO); nhận xét trong kỳ cộng và so sánh, hôm nay tạm tính, ngày thiếu → `inconsistent`; mọi trạng thái của nguồn chỉ đổi khối phản hồi; split hay WorkId trùng → `unavailable` |
| `analytics_responses` (PostgreSQL) | AC-01: ứng viên và ngày khớp oracle Rust từ hàng nguồn qua retry, hòa điểm (WorkId nhỏ trước), rút Thấm, đổi revision, gỡ nhận xét. AC-02/03: rút, ẩn, xóa tác phẩm, xóa tài khoản tác giả và đổi revision rơi ra ở lần đọc kế tiếp khi chưa có lượt chạy; lượt sau không còn ứng viên đó; replay hàng của lượt cũ không phục hồi. AC-04: `EXPLAIN` của câu lệnh job và đường đọc không có quan hệ `saved_*` hay `work_view*`. Dọn 90 ngày, lỗi khóa chỉ ở nguồn `responses`, tắt job đánh dấu cả hai nguồn; rollback/áp lại migration |
| `staff_session::analytics` (PostgreSQL) | Fixture hợp đồng gồm khối phản hồi; Top 10 của fixture `small` khớp hàng lưu, nhận xét kỳ khớp tổng ngày; nguồn chưa chạy là `not_collected`; lỗi đọc khối lượt xem không đổi khối phản hồi |
| Admin `api::analytics::tests`, `system::analytics::tests` | Giải mã hàng Top; hàng gửi kèm trạng thái không cho số không vẽ; chữ ô và ghi chú `partial` |

## Người đóng góp và quay lại (#1033)

Migration [`20261231000000_analytics_contributors.sql`](../../../services/vink-app/migrations/20261231000000_analytics_contributors.sql)
chỉ thêm (rollback: [`.down.sql`](../../../services/vink-app/migrations-rollback/20261231000000_analytics_contributors.down.sql),
dữ liệu dẫn xuất; chạy trước rollback của #1032):
- nguồn `contributors` trong `analytics_source_state`, với lease, watermark, lỗi và `disabled_at` riêng;
- `analytics_contributor_days(day, principal_id)`: S(D), trung gian theo người **chỉ cho job**, tối đa 35 ngày (ANL-11).
  Không có WorkId, IP, UA, URL, nội dung hay ID phiên. Phép đọc Staff không chạm bảng này;
- `analytics_contributor_windows(last_day, days, contributors)`: DAU/WAU/MAU;
- `analytics_contributor_returns(first_day, last_day, lag, people, size, returned)`: một dải cohort của một độ trễ.

[`persistence::analytics::contributors::pass`](../../../services/vink-app/src/persistence/analytics/contributors.rs) chạy
sau hai nguồn kia trong cùng nhịp của `vink-worker`, trong **một** transaction sau khi nhận lease:
1. xóa mọi hàng S(D) rồi dựng lại 35 ngày tính tới hôm nay từ bảng owner: lần công khai đầu `exact` của tác phẩm còn đọc
   được (`works.owner_id`) và nhận xét gốc, phản hồi đang công khai trên tác phẩm đọc được (`comments.author_id`); bỏ
   bot và principal có `account_deletions` hoặc `social_retirements`. Một người nhiều hành động trong ngày là một hàng;
2. thay sáu cửa sổ (1/7/30 ngày kết thúc hôm qua và hôm nay) và các dải cohort của kỳ 7/30 ngày kết thúc hai ngày đó,
   đều tính từ S(D) vừa dựng;
3. ghi `coverage_from` = đầu ngày cũ nhất còn giữ, đẩy watermark, trả lease.

**Lựa chọn kỹ thuật (`open_technical` của #1033).**
- **Dựng lại mỗi lượt thay vì cập nhật dần.** 35 ngày nguồn owner nhỏ (một câu lệnh trên `work_first_publications` và
  `comments`), nên mỗi lượt dựng lại từ đầu. Nhờ vậy xóa hay retire tài khoản, tác phẩm không còn đọc được hay nhận xét bị
  gỡ đều rời S(D) ở lượt kế tiếp, và replay hàng của lượt cũ bị thay hết (AC-04). Số gộp không định danh ai.
- **Cohort theo ngày quay lại trong kỳ.** Theo [ANL-M-12](metric-dictionary.md#anl-m-12--quay-lại-đóng-góp-d1d7d30),
  với kỳ trọn từ đầu đến cuối, lấy `D ∈ [đầu − n, cuối − n]`. Tử và mẫu tính theo người-ngày.
  Ngưỡng 10 dùng số người khác nhau trong mẫu.
- **35 ngày cắt cohort cũ.** Dải cohort bắt đầu không sớm hơn ngày cũ nhất còn giữ, nên D7 của kỳ 30 ngày và D30 là
  `partial` (D30: chỉ bốn ngày quay lại cuối kỳ), ghi rõ khoảng phủ. Giữ quá 35 ngày cần đổi ANL-11.
- **Chống suy ngược giữa hai kỳ.** Kỳ 7 và 30 ngày cùng kết thúc hôm qua, nên cohort của tuần là một phần của tháng.
  Tháng, tuần và phần còn lại đi qua `disclose_cohorts` như một phân hoạch: tuần chỉ hiện khi cả phần còn lại qua ngưỡng
  (hoặc tuần chính là tháng), tháng chỉ hiện khi tháng đủ 10 người. Mẫu 0 hiện 0/0 (“Không có cohort trong kỳ”).
- **Không so sánh.** Hợp đồng #1029 không có `change` cho người đóng góp và tỷ lệ. DAU/WAU/MAU là số toàn site, không ẩn.
- **Hôm nay.** DAU/WAU/MAU tính tới watermark; tỷ lệ là `not_collected` vì ngày quay lại hôm nay chưa kết thúc.
- **Seed/test (ANL-OD-02).** Không loại theo principal; trang ghi rằng môi trường có dữ liệu mẫu thì số gồm cả dữ liệu mẫu.

**Test.**

| Test | Kiểm |
| --- | --- |
| `domain::analytics::tests` (unit) | `KEPT_DAYS`, `LAGS` khớp từ điển; dải cohort của tuần, tháng, phần còn lại theo ngày quay lại; cắt ở ngày cũ nhất còn giữ; các dải một lượt cần tính |
| `http::staff_analytics::tests` (unit) | Cửa sổ của ngày cuối kỳ, không so, thiếu cửa sổ → `not_computed`; D1 hiện, D7 ẩn vì tuần 8 người, D30 `partial`; tuần ẩn khi phần còn lại nhỏ; tháng dưới 10 người ẩn cả hai kỳ; mẫu 0 là 0/0; dải thiếu hoặc mâu thuẫn → `unavailable`; mọi trạng thái nguồn chỉ đổi khối thành viên |
| `analytics_contributors` (PostgreSQL) | AC-01: S(D), cửa sổ và mọi dải khớp oracle Rust trên fixture `small`; WAU < Σ DAU. AC-02: người quay lại đúng D+1, D+7, D+30 vào tử một lần, người quay lại D+6/D+8 không vào tử D7. AC-03: lệnh `dev-seed` bị từ chối ở production. Ở local, lần công khai đầu của tác giả mẫu được tính. Lượt xem đã ghi, thao tác Staff tạm dừng kiểm duyệt tự động, nhận xét chờ duyệt, bị từ chối, bị gỡ và Thấm đều không tạo ngày đóng góp. AC-04: biên 35 ngày và dịch theo ngày; xóa, retire tài khoản rồi replay hàng cũ không phục hồi số; phép đọc Staff chạy khi S(D) bị khóa; lỗi khóa chỉ ghi ở nguồn `contributors`; rollback/áp lại migration |
| `staff_session::analytics` (PostgreSQL) | Fixture hợp đồng gồm khối thành viên; trên fixture `small`, DAU/WAU/MAU bằng hàng lưu |
| Admin `system::analytics::tests` | Tử/mẫu người-ngày, nhãn ẩn, ghi chú `partial`, ghi chú hôm nay, “Không có cohort trong kỳ”, giải thích lượt đọc, thao tác Staff, dữ liệu mẫu và ngày quay lại |

**Đo riêng nguồn `contributors`** trên PostgreSQL 17.11, macOS arm64, profile test, mã `0c7fce9a`.
Chạy `DATABASE_URL="$VINK_TEST_DATABASE_URL" ./tools/local-budget run -- cargo test --locked -p vink-app --test postgres large_contributors_measurement -- --ignored --nocapture` trên cluster thử.
Fixture `large` của #1026 khớp checksum `98d4fde0f42135d6ae5563579f10ce20`.
Lượt đầu với bảng rỗng mất 236,9 ms. Trong 20 lượt lặp, p50 là 283,8 ms và p95 là 335,6 ms
(hạng 10 và 19). Cả 28.434 người-ngày, 6 cửa sổ và 14 dải cohort đều khớp phép tính độc lập từ
nguồn sau lượt đầu và lượt cuối. Thời gian chỉ tính `contributors::pass` với giới hạn mặc định,
không gồm nạp dữ liệu hay đối chiếu. Phép đo tải Product thuộc #1036.

## Tài khoản mới (#1034)

Worker yêu cầu cập nhật `identity_accounts` qua `attempted_at` ở DB App mỗi nhịp.
Yêu cầu mới thu hồi lease cũ để RPC đang chạy không thể ghi kết quả hoặc lỗi cho lượt mới.
Trong Compose, chỉ App có socket gọi Identity. App kiểm tra yêu cầu mỗi 15 giây,
nhận lease rồi trả kết nối trước khi gọi [RPC](../../../services/vink-identity/contracts/rpc/v1/README.md).
Mốc trước RPC theo đồng hồ DB App là watermark bảo thủ. App kiểm tra lại lease và
trạng thái job trước khi thay 90 ngày (kể cả hôm nay) cùng watermark trong một giao dịch.
Lượt lỗi giữ watermark cũ và chỉ ẩn số đăng ký. Lượt kế tiếp tính lại toàn cửa sổ.
Worker dọn ngày hết hạn kể cả khi Identity lỗi. Nếu tắt job, dừng thu và hiển thị số.

Kiểm chứng bằng `accounts_created_by_vietnam_day` trên PostgreSQL Identity và
`staff_session::analytics` trên PostgreSQL App. Test mất socket dùng phiên Staff
giả lập để tách lỗi nguồn khỏi lỗi xác thực. Khi Identity ngừng toàn bộ, việc
xác thực phiên Staff vẫn có thể thất bại trước khi đọc thống kê.

## Tìm kiếm không có kết quả (#1035)

Migration [`20270101000000_analytics_search.sql`](../../../services/vink-app/migrations/20270101000000_analytics_search.sql)
chỉ thêm (rollback: [`.down.sql`](../../../services/vink-app/migrations-rollback/20270101000000_analytics_search.down.sql);
không có lịch sử nào khác để dựng lại, App mới bắt đầu đếm lại từ lần khởi động đầu):
- `analytics_search_state`: một hàng, của `vink-app serve` chứ không phải của job: `coverage_from`, watermark, `run_id` của
  tiến trình đang đếm (NULL sau khi dừng sạch), `disabled_at` khi tắt thu mẫu, loại lỗi flush gần nhất;
- `analytics_search_days(day, requests, empty, dropped)` và `analytics_search_group_days(day, tag_id, requests, empty)`:
  số cộng dồn theo ngày Việt Nam, giữ 90 ngày. Một ngày không có hàng là ngày không có mẫu;
- `analytics_search_gaps(gap_from, gap_until)`: khoảng mà mẫu đã mất.

Không bảng nào có cột chữ ngoài loại lỗi hữu hạn: không từ khóa, hash của từ khóa, URL, Referer, phiên hay người.

**Trên đường tìm.** [`list_works`](../../../services/vink-app/src/http/api.rs) chỉ tạo mẫu sau khi `discover_works` thành
công, cho trang đầu (không cursor hoặc cursor trắng), `GET` (không `HEAD`), không có header prefetch/prerender
(`Sec-Purpose`, `Purpose`, `X-Purpose`, `X-Moz: prefetch`) và khi use case báo có `q` sau chuẩn hóa. Mẫu
([`SearchSample`](../../../services/vink-app/src/analytics_search.rs)) chỉ có cờ rỗng và tối đa bốn nhóm: tag của mỗi bộ lọc
đã giải quyết thành tag đang dùng (canonical hoặc alias), chủ đề con quy về chủ đề gốc; bộ lọc không tồn tại hoặc đã ngừng
dùng không cho nhóm. `SearchSamples::record` là hàm đồng bộ: khóa ngắn một bảng đếm trong bộ nhớ theo (ngày, nhóm), cộng
một, trả về. Không SQL, I/O, `await` hay chuỗi nào. Bảng đếm giữ tối đa 4.096 khóa nhóm; mẫu cần khóa mới khi đã đầy bị bỏ
nguyên mẫu và cộng vào `dropped` của ngày. Response, ETag và số câu SQL của request không đổi dù thu mẫu bật, tắt hay
đầy. `304` vẫn là mẫu vì origin đã chạy tìm kiếm. Lần render SSR đầu của trang Khám phá gọi use case trực tiếp, không
qua API, nên không là mẫu (ANL-M-13 đo “tại API”).

**Ngoài đường tìm.** [`SearchCollector`](../../../services/vink-app/src/analytics_search.rs) là một task của `vink-app serve`:
1. Lúc khởi động, [`search::open`](../../../services/vink-app/src/persistence/analytics/search.rs) nhận nguồn cho tiến trình
   này. Nếu tiến trình trước chưa dừng sạch (`run_id` còn) hoặc thu mẫu đã tắt, ghi khoảng thiếu phủ từ watermark tới lúc
   tiến trình này bắt đầu nhận request. Lần đầu đặt `coverage_from`. Mở lỗi thì thử lại; mẫu chờ trong bộ nhớ.
2. Mỗi phút đổi bảng đếm lấy bảng rỗng (giữ khóa trong O(1)) và cộng lô vào hàng ngày trong một transaction ngắn
   (`statement_timeout` 2 s, `lock_timeout` 100 ms): `INSERT … ON CONFLICT … + EXCLUDED`, nên hai tiến trình không ghi đè
   nhau. Còn giữ nguồn thì watermark lên tới lúc đổi bảng; xóa hàng và khoảng cũ hơn 90 ngày. Flush lỗi thì ghi loại lỗi,
   trả lô vào bảng đếm (khóa nhóm không còn chỗ thì bỏ, mẫu vẫn ở tổng ngày) và watermark đứng yên, nên số thành `stale`
   sau 15 phút chứ không sai.
3. Khi tắt, sau khi server ngừng nhận request, flush lần cuối và trả nguồn (`run_id` NULL) trong cùng transaction. Không
   kịp trong 5 giây thì lần khởi động sau ghi khoảng thiếu phủ.

`VINK_ANALYTICS_SEARCH=enabled|disabled` (mặc định `enabled`): `disabled` không đếm gì, ghi `disabled_at`, và overview
báo `disabled` với lý do `collection_disabled`. Log của bộ đếm chỉ có số nguyên và loại lỗi hữu hạn (`requests`,
`dropped`, `dropped_total`, `failure`). Mỗi lô chỉ cộng mẫu rơi vào `dropped_total` một lần khi ghi thành công
hoặc kết thúc lần ghi cuối lúc dừng. Lô còn chờ thử lại giữ số mẫu rơi của chính nó.

**Khối tìm kiếm của overview.** Một transaction đọc riêng (permit như các khối khác) lấy trạng thái, hàng ngày của kỳ,
tổng theo nhóm, khoảng thiếu phủ và nhãn tag. Trạng thái theo `reading::assess` trên `coverage_from`/watermark; khoảng
thiếu phủ chạm phần kỳ đã phủ biến mọi số thành `partial` không khoảng phủ (mất mẫu, không rõ bao nhiêu). `empty_results`
là tử/mẫu của mẫu quan sát được; `dropped_samples` hiện cạnh đó, không gộp vào tỷ lệ; không so với kỳ trước. Nhóm hiện khi
có từ 20 mẫu trong kỳ (ANL-08, chống nhiễu), nhiều mẫu trước. Một mẫu lọc nhiều nhóm tính ở mỗi nhóm nên các hàng chồng
nhau, không phải phân hoạch. Tag không còn trong catalog không có nhãn nên không có hàng, mẫu vẫn ở tổng. Hàng mâu thuẫn
(rỗng > mẫu, nhóm > tổng) → `unavailable` (`inconsistent`).

### CHOICE-02 · bộ đếm Search

[`analytics_search::tests::choice_02_measurement`](../../../services/vink-app/src/analytics_search/tests.rs) (`--ignored`):
8 luồng handler, mỗi luồng 100.000 mẫu, 60 nhóm, một phần tư rỗng; đo thời gian từng lần gọi ghi mẫu ở phía handler. A là
bảng đếm này (luồng flush đổi bảng mỗi 10 ms). B là `tokio::sync::mpsc::channel(1024)`, `try_send`, một task consumer
gom lô. Máy: Intel Core Ultra 7 155H, 22 luồng, Linux 7.0, rustc 1.100.1, vink-app `opt-level=3`
(`--config 'profile.test.package.vink-app.opt-level=3'`), máy dùng chung nên đuôi có nhiễu lịch CPU. `held` là byte của
khóa và số (A) hoặc bộ đệm kênh (B). RSS đo được tăng 0–8 KiB ở mọi trường hợp có nhịp, dưới độ phân giải của phép đo.

| Tải | Cách | p50 | p95 | p99 | Mẫu rơi | Giữ |
| --- | --- | --- | --- | --- | --- | --- |
| Có nhịp (20 µs việc mỗi lần tìm) | A, flush chạy | 0,8 µs | 1,8 µs | 3,9 µs | 0 | 2,4 KB |
| | A, flush dừng | 0,8 µs | 1,6 µs | 4,6 µs | 0 | 2,4 KB |
| | A, đầy | 0,5 µs | 1,2 µs | 2,9 µs | 800.000 (đều đếm) | 164 KB |
| | B, consumer chạy | 0,6 µs | 2,5 µs | 4,1 µs | 0 | 90 KB |
| | B, consumer dừng | 0,3 µs | 0,4 µs | 0,6 µs | 798.976 | 90 KB |
| Dồn dập (không nghỉ) | A, flush chạy | 4,4 µs | 22 µs | 36 µs | 0 | 2,4 KB |
| | B, consumer chạy | 0,4 µs | 1,0 µs | 1,2 µs | 701.793 | 90 KB |

Kết luận: hai cách đều dưới xa mục tiêu +1 ms p95 (ANL-12), ở tải 400.000 lần tìm/giây, cao hơn tải thật nhiều bậc. Khi
consumer dừng, B bỏ mọi mẫu sau 1.024 (đúng tình huống DB chậm hay lỗi), còn A vẫn đếm đủ và chỉ giữ vài KB. B cũng rơi
88% mẫu khi dồn dập dù consumer vẫn chạy. A không cần task consumer hay vòng đời kênh riêng, nên là cách nhỏ nhất đạt
phép đo. Giá của A là tranh chấp khóa khi nhiều luồng ghi dồn dập (p95 22 µs, đuôi tới ~1,5 ms khi luồng giữ khóa bị lịch
CPU chen ngang); chia shard nếu tải thật chạm ngưỡng đó. Build debug chậm hơn khoảng 4 lần ở phần găng nhưng thứ tự
kết luận không đổi. Độ trễ đầu cuối của tìm kiếm nằm trong [phép A/B #1036](#ngân-sách-product).

**Test.**

| Test | Kiểm |
| --- | --- |
| `analytics_search::tests` (unit) | Mẫu chỉ giữ cờ và tối đa bốn nhóm khác nhau; tắt thì không đếm; đếm theo ngày Việt Nam qua nửa đêm; bảng đầy bỏ nguyên mẫu và đếm `dropped`, đổi bảng giải phóng khóa; flush lỗi trả lô trong giới hạn; cờ cấu hình là allowlist; dừng cắt ngang lúc chờ |
| `http::staff_analytics::tests` (unit) | Fixture: 60/500, 3 mẫu mất, nhóm 120/26/20 hiện, 19 ẩn; khoảng thiếu phủ trong kỳ → `partial` không khoảng phủ, ngoài kỳ không ảnh hưởng; tắt thu mẫu (`collection_disabled`), tắt phục vụ, đọc lỗi, chưa thu, phủ một phần, cũ có lý do; hôm nay tạm tính; hàng mâu thuẫn → `inconsistent`; tag rời catalog |
| `analytics_search` (PostgreSQL) | AC-01: chỉ trang đầu thành công có `q` là mẫu (khớp, không khớp, lọc thể loại, chủ đề con tính dưới gốc, tag không tồn tại, trang có trang sau); không là mẫu: trang sau cursor, `q` trắng, feed mặc định, chỉ lọc tag, `q` bị từ chối, `HEAD`, prefetch, tìm trong Bàn viết và tác phẩm của tôi, lỗi DB; `304` vẫn là mẫu. AC-02: email, số điện thoại, tên riêng, tiếng Việt có dấu (nguyên văn, chữ thường, percent-encode, SHA-256) không có trong hàng, payload Staff hay log của request, flush và phép đọc; các bảng không có cột chữ ngoài `failure`. AC-03/AC-04: tắt, bật, đầy cho cùng byte, ETag và số câu SQL (đếm qua sự kiện `sqlx::query`); bảng đầy đếm mẫu mất. Lượt, flush cộng dồn, dừng sạch không có khoảng, dừng không flush và tắt thu mẫu có khoảng, lượt mất nguồn vẫn cộng mà không đẩy watermark, xóa sau 90 ngày; collector flush theo nhịp, giữ lô khi bảng không ghi được, đóng lượt khi dừng, bị hủy thì lần sau ghi khoảng; rollback rồi áp lại migration |
| `staff_session::analytics` (PostgreSQL) | Fixture hợp đồng gồm khối tìm kiếm; chưa thu → `not_collected`; khối lượt xem lỗi không đổi khối tìm kiếm |
| Admin `api::analytics::tests`, `system::analytics::tests` | Giải mã nhóm; ghi chú khoảng thiếu phủ; `collection_disabled`; nhóm chỉ vẽ cạnh tỷ lệ có số |

## Luật thuần (#1027)

Module `domain::analytics` không đọc đồng hồ, DB hay mạng: `now` và độ phủ của nguồn là tham số. Test kiểm điều này bằng cách quét mã nguồn.

| Module | Quyết định |
| --- | --- |
| `period` | Ngày Việt Nam theo `VIEW_DAY_OFFSET` của Lượt xem. Kỳ 7/30 ngày trọn kết thúc ở ngày đã hết. Hôm nay tính tới watermark. Kỳ trước liền kề cùng độ dài. |
| `reading` | Một `Status` cho mỗi số, theo thứ tự ưu tiên: chưa có nguồn, tắt, lỗi, chưa thu, ẩn, thiếu một phần, cũ, đã quan sát. `Cell` bỏ giá trị khi trạng thái không cho hiện số. Ngưỡng cũ `STALE_AFTER` = 15 phút. `assess_current` (#1032) cho số hiện tại tại watermark (bảng Top); `Incomplete` là bảng Top có thể thiếu dòng, lên wire là `partial` không khoảng phủ. |
| `compare` | Chênh lệch tuyệt đối và `Ratio` giữ tử/mẫu. Từ 0 lên là `New`; hai số 0 là `Unchanged`. Không so khi một bên tạm tính, ẩn, lỗi hoặc thiếu kỳ. |
| `contributors` | `LAGS` = 1/7/30, `KEPT_DAYS` = 35 (#1033). `Partition` cho dải cohort của tháng, tuần và phần còn lại theo ngày quay lại trong kỳ, không sớm hơn ngày cũ nhất còn giữ; `cohorts_to_compute` là các dải một lượt cần tính. |
| `disclosure` | `MIN_WORKS` 5, `MIN_AUTHORS` 3, `MIN_COHORT` 10, `MIN_SEARCH_REQUESTS` 20. Tập ẩn của một phân hoạch rỗng hoặc có ít nhất hai ô. Phần còn lại lớn hơn 0 và qua ngưỡng theo cận dưới (một ô ẩn phải tự đạt ngưỡng); với cohort, phần còn lại phải vừa có người quay lại vừa có người không quay lại. Không còn ô nào hiện được thì chỉ trả tổng. Bảng hai chiều không thuộc luật này. |
| `top` | Mỗi bảng một đơn vị. Xếp giảm dần, hòa theo khóa tăng dần, bỏ giá trị 0. `TOP_CANDIDATES` = 50; `exact` (#1032): bảng đúng khi job giữ ít hơn K ứng viên hoặc còn ít nhất 10 ứng viên đủ điều kiện. |
