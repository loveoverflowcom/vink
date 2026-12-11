# Thống kê quản trị · registry triển khai và bàn giao

| Chiều | Trạng thái hiện tại |
| --- | --- |
| Sản phẩm | Q01–Q11 của [Epic #971](https://github.com/loveoverflowcom/vink/issues/971) là quyết định phạm vi theo ủy quyền ngày 09/12/2026. [PRD §20](../../product/requirements.md#20-thống-kê-quản-trị-analytics-r1) giữ mục tiêu; [đặc tả](README.md) giữ ANL-01..12, ANL-M-01..13 và ANL-INV-01..04. ANL-OD-01 và ANL-OD-02 chờ chủ sản phẩm ([từ điển](metric-dictionary.md#quyết-định-còn-chờ-chủ-sản-phẩm)). |
| Registry quyết định | [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) · `PENDING`. Chưa có lời duyệt chỉ đích danh revision/hash này theo [quy tắc signoff](../../decisions/signoffs/decision-registry/VDR-DECISION-SIGNOFF.r1.toml). |
| Kiến trúc | `DESIGN_PROPOSED`: nguồn owner → job trong `vink-worker` → bảng `analytics_*` của App → một phép đọc Staff Protobuf → `apps/vink-admin-web` ([sơ đồ](metric-dictionary.md#bất-biến-và-ranh-giới)). CHOICE-01 `DESIGN_PROPOSED` A theo [số đo #1026](#choice-01--nguồn-lượt-xem); CHOICE-02 còn `OPEN`. |
| Triển khai | `PARTIAL`: luật thuần `services/vink-app/src/domain/analytics/` (#1027), chưa có caller production; fixture và phép đo của #1026 chỉ ở lane test PostgreSQL. Chưa có migration, job, endpoint hay UI Analytics. |
| Kiểm chứng | Kiểm tĩnh tài liệu (#1025). Unit và property test của luật thuần (#1027): `cargo xtask verify unit app --filter domain::analytics`. Fixture tất định, EXPLAIN và p50/p95 ba cỡ trên PostgreSQL 17, baseline Product release tại `develop@18956e8` (#1026, [số đo](#fixture-và-số-đo-1026)). Chưa có test PostgreSQL hay browser cho chức năng Analytics. |

## Lát và trạng thái

| Lát | Issue | Owner | Trạng thái |
| --- | --- | --- | --- |
| 1 · Từ điển, SSOT | [#1025](https://github.com/loveoverflowcom/vink/issues/1025) | `docs/domains/analytics` | Tài liệu, merge qua [#1037](https://github.com/loveoverflowcom/vink/pull/1037) |
| 2 · Fixture, EXPLAIN, baseline, CHOICE-01 | [#1026](https://github.com/loveoverflowcom/vink/issues/1026) | Lane test PostgreSQL của App | `IMPLEMENTED` ở lane test: fixture ba cỡ, EXPLAIN, chi phí ghi, baseline Product, CHOICE-01 |
| 3 · Luật thuần | [#1027](https://github.com/loveoverflowcom/vink/issues/1027) | `services/vink-app/src/domain/analytics` | `IMPLEMENTED`, chưa có caller: kỳ, trạng thái, so sánh, ẩn ô, Top-K |
| 4 · Job + rollup lượt xem | [#1028](https://github.com/loveoverflowcom/vink/issues/1028) | `vink-worker`, `analytics_*` | `NOT_IMPLEMENTED` |
| 5 · Staff API | [#1029](https://github.com/loveoverflowcom/vink/issues/1029) | `vink.staff.analytics.v1`, `http/staff_analytics` | `NOT_IMPLEMENTED` |
| 6 · Trang Admin | [#1030](https://github.com/loveoverflowcom/vink/issues/1030) | `apps/vink-admin-web/src/system` | `NOT_IMPLEMENTED` |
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

## Luật thuần (#1027)

Module `domain::analytics` không đọc đồng hồ, DB hay mạng: `now` và độ phủ của nguồn là tham số. Test kiểm điều này bằng cách quét mã nguồn.

| Module | Quyết định |
| --- | --- |
| `period` | Ngày Việt Nam theo `VIEW_DAY_OFFSET` của Lượt xem. Kỳ 7/30 ngày trọn kết thúc ở ngày đã hết. Hôm nay tính tới watermark. Kỳ trước liền kề cùng độ dài. |
| `reading` | Một `Status` cho mỗi số, theo thứ tự ưu tiên: chưa có nguồn, tắt, lỗi, chưa thu, ẩn, thiếu một phần, cũ, đã quan sát. `Cell` bỏ giá trị khi trạng thái không cho hiện số. Ngưỡng cũ `STALE_AFTER` = 15 phút. |
| `compare` | Chênh lệch tuyệt đối và `Ratio` giữ tử/mẫu. Từ 0 lên là `New`; hai số 0 là `Unchanged`. Không so khi một bên tạm tính, ẩn, lỗi hoặc thiếu kỳ. |
| `disclosure` | `MIN_WORKS` 5, `MIN_AUTHORS` 3, `MIN_COHORT` 10, `MIN_SEARCH_REQUESTS` 20. Tập ẩn của một phân hoạch rỗng hoặc có ít nhất hai ô. Phần còn lại lớn hơn 0 và qua ngưỡng theo cận dưới (một ô ẩn phải tự đạt ngưỡng); với cohort, phần còn lại phải vừa có người quay lại vừa có người không quay lại. Không còn ô nào hiện được thì chỉ trả tổng. Bảng hai chiều không thuộc luật này. |
| `top` | Mỗi bảng một đơn vị. Xếp giảm dần, hòa theo khóa tăng dần, bỏ giá trị 0. |
