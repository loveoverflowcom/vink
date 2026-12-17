# Người theo dõi và Đang theo dõi R6

Hướng Quiet Lavender đã duyệt tại [#590](https://github.com/loveoverflowcom/vink/issues/590).
[#714 ngày 30/11](https://github.com/loveoverflowcom/vink/issues/714) cập nhật header và quy tắc
Đang theo dõi. Ảnh ngày 26/11 giữ vai trò mốc lịch sử. Back dùng API của
[Tài khoản và Chỉnh hồ sơ R5](../accounts/account-profile-design.md).

| Vùng | Bố cục và tương tác |
| --- | --- |
| R1 Đầu trang | Cùng trục với hồ sơ công khai. Back dẫn về hồ sơ canonical và dùng tên đích làm nhãn. Back ở trên surface; danh tính và avatar khoảng 64 CSS px dùng chung surface tonal bo góc với bộ chọn hướng. H1 hiển thị bút danh và có tên tiếp cận chứa hướng hiện tại. Handle phụ chỉ đến từ địa chỉ canonical đã cấp. |
| R2 Hướng quan hệ | Nhãn Người theo dõi và Đang theo dõi theo thứ tự cố định, căn trái và xuống hàng khi thiếu chỗ. Hướng hiện tại dùng nền tonal và `aria-current` khi có hai hướng, nhấn số nếu projection cấp. Hướng còn lại là link khi quyền đọc đã xác nhận. Nếu chỉ có một hướng, trình bày nhãn của hướng đó. |
| R3 Danh sách | Mỗi hàng phẳng có một đích `AuthorIdentity` gồm avatar khoảng 48 CSS px, bút danh đậm và handle thứ cấp. Hàng dùng nền trang, cách nhau bằng khoảng trống. Nhãn Theo dõi lẫn nhau ở ngoài link, chỉ hiện trong projection của chủ hồ sơ. |
| R4 Trạng thái | Count của hướng hiện tại đến từ phép đọc danh sách đã được cấp quyền. Trang đầu rỗng dùng `EmptyState` cỡ đầy đủ và minh hoạ SVG máy bay giấy trên trang sách trong vùng nội dung còn trống. Dùng câu xác nhận chưa có quan hệ khi count bằng 0. Khi thiếu count, câu chỉ mô tả danh sách đang hiển thị. Trang sau rỗng giữ link Về trang đầu. Các nhánh phục hồi dùng bố cục trạng thái trang theo bảng bên dưới. |

[RelationshipList](../../../apps/vink-web/src/pages/follow.rs) giữ ID điều hướng, href, con trỏ và phạm
vi phiên. Điều hướng dùng link thật trên cả SSR và sau hydrate. Trang mới nhận focus ở H1.
Back của trình duyệt có thể đưa focus về hàng hoặc link nguồn nếu còn hợp lệ.

Đối chiếu Product ở 320/390/834/1440 CSS px.
Chủ luôn đọc cả hai hướng; người ngoài chỉ thấy Đang theo dõi khi cặp list và count cùng công khai.
Người theo dõi giữ quyền đọc list/count riêng. Cỡ 100% và 150% lấy từ Giao diện, còn 200%
là kiểm thử root font riêng. Dùng tên dài tiếng Việt, kiểm focus và thử với cả hai theme.

## Quyền riêng tư và phục hồi (#610)

Trong vùng trống của main, trạng thái trang dùng `EmptyState` để gom icon trang trí, H1 cỡ Title
và hành động theo thứ tự đọc. Các nhánh riêng tư và phục hồi danh sách dùng font UI. Khi thiếu
chiều cao, nội dung cuộn cùng trang. ID tiêu đề dùng chung cho focus.

| Trạng thái | Trình bày và đích |
| --- | --- |
| Riêng tư | Icon khóa tonal, **Danh sách riêng tư**, “Chỉ tác giả có thể xem danh sách này.” Một `BackLink` với `show_destination`, luôn hiện ArrowBack và **Về hồ sơ**. Nếu đường dẫn hồ sơ không hợp lệ, dùng `ExploreRecovery` với Explore và **Về Khám phá**. |
| Cursor đã hết hiệu lực | Giải thích vị trí trang đã thay đổi. **Về trang đầu** là link canonical của đúng hướng và bỏ cursor cũ. |
| Hồ sơ đã xóa | Giải thích tài khoản đã xóa và dùng **Về Khám phá**. |
| Không tìm thấy | Dùng `NotFoundContent` của #603 với đích Khám phá. |
| Tạm thời không tải được | **Thử lại** giữ route và cursor. Trước hydrate hoặc khi tắt JS, form GET gửi cùng cursor. |
| Đang tải | Dùng `PendingRead` với nhãn tải. |

`nguoi-theo-doi` là Người theo dõi. `dang-theo-doi` là Đang theo dõi. Nguồn quyền, alias,
trạng thái HTTP, robots và cache thuộc route và App. Back ở trang có kết quả dùng variant
responsive R5.

Hồ sơ, Khám phá và hộp thư tiếp tục sử dụng các trạng thái chung của #603 với đích thuộc
từng route. Lỗi tải thêm và lỗi đọc quyền của hướng còn lại nằm cạnh danh sách còn dùng được.
