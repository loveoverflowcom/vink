# Thống kê quản trị · registry triển khai và bàn giao

| Chiều | Trạng thái hiện tại |
| --- | --- |
| Sản phẩm | Q01–Q11 của [Epic #971](https://github.com/loveoverflowcom/vink/issues/971) là quyết định phạm vi theo ủy quyền ngày 09/12/2026. [PRD §20](../../product/requirements.md#20-thống-kê-quản-trị-analytics-r1) giữ mục tiêu; [đặc tả](README.md) giữ ANL-01..12, ANL-M-01..13 và ANL-INV-01..04. ANL-OD-01 và ANL-OD-02 chờ chủ sản phẩm ([từ điển](metric-dictionary.md#quyết-định-còn-chờ-chủ-sản-phẩm)). |
| Registry quyết định | [VDR-ADMIN-ANALYTICS@r1](../../decisions/proposals/analytics/VDR-ADMIN-ANALYTICS.r1.toml) · `PENDING`. Chưa có lời duyệt chỉ đích danh revision/hash này theo [quy tắc signoff](../../decisions/signoffs/decision-registry/VDR-DECISION-SIGNOFF.r1.toml). |
| Kiến trúc | `DESIGN_PROPOSED`: nguồn owner → job trong `vink-worker` → bảng `analytics_*` của App → một phép đọc Staff Protobuf → `apps/vink-admin-web` ([sơ đồ](metric-dictionary.md#bất-biến-và-ranh-giới)). CHOICE-01 và CHOICE-02 còn `OPEN`. |
| Triển khai | `NOT_IMPLEMENTED`: chưa có migration, job, endpoint hay UI Analytics. |
| Kiểm chứng | Chỉ có kiểm tĩnh tài liệu (#1025). Chưa có benchmark, PostgreSQL hay browser cho Analytics. |

## Lát và trạng thái

| Lát | Issue | Owner | Trạng thái |
| --- | --- | --- | --- |
| 1 · Từ điển, SSOT | [#1025](https://github.com/loveoverflowcom/vink/issues/1025) | `docs/domains/analytics` | Tài liệu |
| 2 · Fixture, EXPLAIN, baseline, CHOICE-01 | [#1026](https://github.com/loveoverflowcom/vink/issues/1026) | Lane test PostgreSQL của App | `NOT_IMPLEMENTED` |
| 3 · Luật thuần | [#1027](https://github.com/loveoverflowcom/vink/issues/1027) | `services/vink-app/src/domain/analytics` | `NOT_IMPLEMENTED` |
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
| CHOICE-01 · nguồn lượt xem | `OPEN` | #1026: EXPLAIN đọc theo dải ngày trên `work_view_days` (khóa `(work_id, day)`, chưa có index theo `day`), có và không có index, chi phí ghi trên đường record view; hướng khóa bẩn dựa trên `work_view_receipts` (giữ 24 giờ) chỉ dùng kèm đối soát định kỳ. |
| CHOICE-02 · bộ đếm Search | `OPEN` | #1035: so p95, RSS và mẫu rơi giữa bộ đếm trong bộ nhớ và hàng đợi `try_send`. |
