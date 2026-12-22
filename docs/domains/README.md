# Tài liệu theo miền

Mỗi thư mục tập hợp đặc tả, thiết kế và bằng chứng triển khai của cùng một miền. README của miền trình bày các yêu cầu bằng tiếng Việt và phân biệt revision mới nhất với revision có hiệu lực. [Quy tắc nguồn và bằng chứng](../references/specification-ownership.md). Cột quyết định dẫn tới các proposal để đọc trực tiếp trên GitHub. Dùng `cargo xtask decision query --domain DOMAIN` để tra cả revision nhập và trạng thái có hiệu lực. [Quy tắc signoff và lịch sử](../decisions/README.md).

| Miền | Hồ sơ quyết định |
| --- | --- |
| [Thống kê quản trị](analytics/) | [analytics](../decisions/proposals/analytics/) |
| [Tài khoản và xác thực](accounts/) | [account](../decisions/proposals/account/) · [audience-age](../decisions/proposals/audience-age/) |
| [Tuyển tập](collections/) | Tra theo ID trong kho quyết định |
| [Khám phá và phân loại](discovery/) | [discovery](../decisions/proposals/discovery/) · [taxonomy](../decisions/proposals/taxonomy/) · [hashtags](../decisions/proposals/hashtags/) |
| [Thảo luận](discussion/) | [discussion](../decisions/proposals/discussion/) |
| [Biểu cảm](expressions/) | Tra theo ID trong kho quyết định |
| [Ghi nhận văn học](literary-endorsement/) | [endorsement](../decisions/proposals/endorsement/) |
| [Kiểm duyệt](moderation/) | [moderation](../decisions/proposals/moderation/) |
| [Thông báo](notifications/) | [notifications](../decisions/proposals/notifications/) |
| [Đọc công khai](public-reading/) | [public-read](../decisions/proposals/public-read/) |
| [Xuất bản](publication/) | [publication](../decisions/proposals/publication/) |
| [Ấn](reputation/) | [reputation](../decisions/proposals/reputation/) |
| [Lưu bài](saved-works/) | [saved-works](../decisions/proposals/saved-works/) |
| [Hồ sơ và Theo dõi](social-graph/) | [social-graph](../decisions/proposals/social-graph/) |
| [Lượt xem](work-views/) | [work-views](../decisions/proposals/work-views/) |
| [Bàn viết và trình soạn thảo](writing/) | [content](../decisions/proposals/content/) · [editor](../decisions/proposals/editor/) |

Các quyết định xuyên miền sử dụng [nền tảng](../decisions/proposals/platform/), [hệ thống giao diện](../decisions/proposals/ui-system/) và [quy trình quyết định](../decisions/proposals/decision-registry/).

## Phân biệt thuật ngữ xuyên miền

Bảng định tuyến nhanh cho 13 nhóm khái niệm dễ nhầm lẫn giữa các miền; **không** thay thế đặc tả chuẩn và không tự chốt các quy tắc còn `OPEN` hoặc `PENDING`. Tra nghĩa chuẩn, trường hợp biên và trạng thái ký tại owner tương ứng.

| Nhóm thuật ngữ | Ranh giới nghĩa (không gộp) | Owner & trạng thái / điểm mở |
| --- | --- | --- |
| `Work` · `Draft` · `Revision` · `Publication` | `Work` là thực thể tác phẩm ổn định; working `Draft` là bản đang sửa riêng tư có version; `Revision` là snapshot bất biến khi gửi duyệt; `Publication` là con trỏ đang công khai hiện hành | [Writing](writing/README.md#wr-03) · [Publication](publication/README.md#pub-01) · [Literary core](writing/literary-domain-core.md) (`VDR-DOCUMENT-SOURCE-FORMAT@r2` `ACCEPTED`) |
| `Author` · `User` · `Principal` · `Account` | `Account`/`User` thuộc Identity & credential; `Principal` (`PrincipalId`) là định danh bền vững trong App để gắn quyền/sở hữu; `Author` là vai trò chủ sở hữu tác phẩm và hồ sơ công khai | [Accounts](accounts/README.md#acc-01) · [Social Graph](social-graph/README.md#soc-id-01) · [Auth authority](accounts/authentication-authority.md) (`D-05@r1` `PROVISIONAL`) |
| `Username` · `Handle` · `PenName` | `Username` dùng đăng nhập (không hiển thị công khai); `Handle` là định danh URL chuẩn `/@handle` (tombstone khi xóa tài khoản); `PenName` là bút danh tiếng Việt hiển thị công khai, có thể trùng và đổi độc lập | [Accounts](accounts/README.md#acc-03) · [Social Graph](social-graph/README.md#soc-id-02) (`USER-08@r2`, `O-12@r2`, `SOC-ID-02` `PRODUCT_CONFIRMED`) |
| `Approved` · `Published` | `Approved` là kết luận kiểm duyệt cho một snapshot (`Revision`); `Published` là trạng thái đang công khai cần thêm ý định công khai hợp lệ (`audience = Công khai`, `AUD-02`) và transaction chuyển con trỏ | [Publication](publication/README.md#aud-02) · [Moderation](moderation/README.md#mod-02) · [Publication & Moderation](moderation/publication-moderation.md) (`AUD-02` `PRODUCT_CONFIRMED`) |
| `Hidden` · `Private` · `Withdrawn` · `Deleted` | `Private` là audience “Chỉ mình tôi” (chưa công khai không để lại trang); `Hidden` là bài từng công khai chuyển về riêng tư (`PUB-07`); `Withdrawn` (`review_withdrawn`) là bản công khai bị kiểm duyệt thu hồi (`O-17@r2`); `Deleted` là tác giả xóa bài (`PUB-04`/`PUB-05`) | [Publication](publication/README.md#pub-05) · [Author Authority](publication/author-authority.md) (`O-17@r2` `PRODUCT_CONFIRMED`; `O-04@r1`, `O-09@r1` `OPEN`; `O-08@r2`, `O-10@r2`, `O-17@r3` `PENDING`) |
| `Comment` · `Reply` · `Thread` · `Discussion` | `Discussion` là một `Thread` gắn theo `Work`; tầng 1 là `Comment` gốc (`root`), tầng 2 là `Reply` phẳng trong cùng `root` (không lồng nhiều tầng) | [Discussion](discussion/README.md#com-01) · [Discussion core](discussion/core.md) (`D-02-DISCUSSION@r1`, `D-13@r1` `PRODUCT_CONFIRMED`; `O-06@r1`, `O-16@r1` `OPEN`) |
| `Endorsement` · `Reaction` · `Reputation` | `Endorsement` (LVE) là ghi nhận văn học tích cực theo work/comment; `Reaction` là cảm xúc chung bị tách khỏi LVE (`LVE-FR-07`); `Reputation` là chỉ số tổng hợp tính ở backend | [Literary Endorsement](literary-endorsement/README.md#lve-fr-07) · [Expressions](expressions/README.md) · [Reputation](reputation/README.md#rep-01) |
| `Thấm` · `Ưng` · `Ấn` | `Thấm` là ghi nhận dành cho tác phẩm; `Ưng` là ghi nhận dành cho nhận xét/phản hồi; `Ấn` là chỉ số uy tín công khai tổng hợp Ảnh hưởng (`Thấm`) và Đóng góp (`Ưng`) | [Literary Endorsement](literary-endorsement/README.md) · [Reputation](reputation/README.md#rep-01) (`VDR-REPUTATION@r1` `PRODUCT_CONFIRMED`; `VDR-REPUTATION-NAMING@r1` `PENDING`; backend S06 mặc định tắt chờ AC-07) |
| Đọc gần đây · Lượt xem | Đọc gần đây giữ tối đa 16 tác phẩm theo tài khoản và xem trước 15 bài để mở lại. Lượt xem chỉ thống kê và chống trùng, không cung cấp danh sách đọc. | [ACC-05](accounts/README.md#acc-05) · [VIEW-11](work-views/README.md#view-11) · `VDR-PERSONAL-LIBRARY@r2` `PENDING` |
| `SavedWork` · `Collection` | `SavedWork` là danh sách đọc lại riêng tư của từng người đọc (tối đa 10.000 `WorkId`); `Collection` là tuyển tập do tác giả tự sắp xếp các tác phẩm của chính mình (riêng tư hoặc công khai) | [Saved Works](saved-works/README.md#sav-01) · [Collections](collections/README.md#col-01) (`USER-09@r1`, `VDR-PERSONAL-COLLECTIONS@r2`, `VDR-COLLECTIONS-R4@r2` `PRODUCT_CONFIRMED`; `O-01@r1`, `O-02@r1` `OPEN`; `O-01@r2`, `O-02@r2`, `VDR-SAVED-WORKS@r2` `PENDING`) |
| `Report` · `Appeal` · `Case` · `Evaluation` | `Evaluation` là kết quả chạy evaluator (không mang authority); `Case` (`ReviewCase`) là ca hàng chờ kiểm duyệt; `Appeal` là yêu cầu tác giả/người viết xem xét lại; `Report` là báo cáo vi phạm do thành viên gửi | [Moderation](moderation/README.md#mod-02) · [Community Moderation V1](moderation/community-moderation-v1.md) (`ADM-01@r3`, `USER-03@r1` `PRODUCT_CONFIRMED`; `O-15@r2`, `O-18@r1` `OPEN`; `O-15@r3`, `ADM-04@r3`, `VDR-USER-REPORT-ADMISSION@r1`, `VDR-WORK-AI-MODERATION-PILOT@r2` `PENDING`) |
| `Event` · `Notification` · `Delivery` | `Event` là tín hiệu nghiệp vụ từ App/outbox; `Notification` là dòng/nhóm đã gom trong inbox (`Write-time Rollup`, `Seen` ≠ `Read`); `Delivery` là lượt đẩy qua kênh ngoài (như Web Push V1) | [Notifications](notifications/README.md#notif-04) · [Notifications architecture](notifications/architecture.md) · [Web Push V1](notifications/web-push.md) (`VDR-NOTIFICATIONS-WEB-PUSH@r2` `PRODUCT_CONFIRMED`, `VDR-NOTIFICATIONS-WEB-PUSH-CONTRACT@r3` `ACCEPTED`; `VDR-NOTIFICATIONS@r3`, `VDR-NOTIFICATIONS-CONTRACT@r3` `PENDING`) |
| `Scope` · `Fence` · `Epoch` | `Scope` xác định ngữ cảnh truy vấn/phiên của một owner đọc; `Fence` là hàng rào từ chối kết quả/seed cũ hơn (`ticket`, `removal fence`, `standing fence`); `Epoch` là mốc tăng đơn điệu để vô hiệu dữ liệu/lease trước barrier | [Read freshness](public-reading/read-freshness.md#ranh-giới-race-và-an-toàn) · [Read lifecycle model](../../apps/vink-web/behavior/README.md) · [Discussion Web reads](discussion/web-reads.md#scope-và-quyền-sở-hữu) |
| `Receipt` · `ObservedState` | `Receipt` là biên nhận idempotent phía server/storage sau commit bền vững; `ObservedState` là trạng thái client/view đang giữ hoặc đọc thấy (có thể `stale`, `cached_unverified`, `unavailable` hoặc mất ACK) | [Discussion core](discussion/core.md) · [Discussion Web reads](discussion/web-reads.md) · [Read freshness](public-reading/read-freshness.md#owner-và-luồng-hiện-hành) · [Notifications](notifications/README.md#notif-06) · [AGENTS.md](../../AGENTS.md#engineering-boundaries) |
