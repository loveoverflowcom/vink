# Tài liệu theo miền

Mỗi thư mục tập hợp đặc tả, thiết kế và bằng chứng triển khai của cùng một miền. README của miền trình bày các yêu cầu bằng tiếng Việt và phân biệt revision mới nhất với revision có hiệu lực. [Quy tắc nguồn và bằng chứng](../references/specification-ownership.md). Cột quyết định dẫn tới các proposal để đọc trực tiếp trên GitHub. Dùng `cargo xtask decision query --domain DOMAIN` để tra cả revision nhập và trạng thái có hiệu lực. [Quy tắc signoff và lịch sử](../decisions/README.md).

| Miền | Hồ sơ quyết định |
| --- | --- |
| [Tài khoản và xác thực](accounts/) | [account](../decisions/proposals/account/) · [audience-age](../decisions/proposals/audience-age/) |
| [Bộ sưu tập](collections/) | Tra theo ID trong kho quyết định |
| [Khám phá và phân loại](discovery/) | [discovery](../decisions/proposals/discovery/) |
| [Thảo luận](discussion/) | [discussion](../decisions/proposals/discussion/) |
| [Biểu cảm](expressions/) | Tra theo ID trong kho quyết định |
| [Ghi nhận văn học](literary-endorsement/) | [endorsement](../decisions/proposals/endorsement/) |
| [Kiểm duyệt](moderation/) | [moderation](../decisions/proposals/moderation/) |
| [Thông báo](notifications/) | [notifications](../decisions/proposals/notifications/) |
| [Đọc công khai](public-reading/) | [public-read](../decisions/proposals/public-read/) |
| [Xuất bản](publication/) | [publication](../decisions/proposals/publication/) |
| [Điểm Vink](reputation/) | [reputation](../decisions/proposals/reputation/) |
| [Lưu bài](saved-works/) | [saved-works](../decisions/proposals/saved-works/) |
| [Hồ sơ và Theo dõi](social-graph/) | [social-graph](../decisions/proposals/social-graph/) |
| [Lượt xem](work-views/) | [work-views](../decisions/proposals/work-views/) |
| [Bàn viết và trình soạn thảo](writing/) | [content](../decisions/proposals/content/) · [editor](../decisions/proposals/editor/) |

Các quyết định xuyên miền sử dụng [nền tảng](../decisions/proposals/platform/), [hệ thống giao diện](../decisions/proposals/ui-system/) và [quy trình quyết định](../decisions/proposals/decision-registry/).
