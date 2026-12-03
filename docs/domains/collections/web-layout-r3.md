# Bộ sưu tập · LayoutSpec R3.1

DESIGN_PROPOSED · NO_APPROVED_REFERENCE · #814 · baseline c21625a10230d29a183d67b613822150b272ef06. Source R3 gốc 1JC1SqpR0Vz6v5NpMrHQkcJC7mTiQSzlg, MD5 7f8b6989e345589fc44e0394d1a88a81. R3.1 dùng các hàng êm, tên bài là nội dung chính, bán kính theo token gần 15px, không bóng. Mẫu trong concept chỉ phục vụ bố cục.

## Quyết định
- CHOICE-01. ReadFailure cho lỗi đọc với Refresh. Toàn vùng dùng Tonal, khi giữ được dữ liệu dùng thông báo inline. Cursor cũ có hành động Về trang đầu. Lỗi ghi chưa nhận ACK dùng cùng khóa và payload.
- CHOICE-02. Với 12 bài, tên dài và một lệnh pending ở 320px/200%, list–detail hai cột cần thu gọn và chuyển focus khi đổi cột. Một cột mở chi tiết trên cùng route cho phép chọn bộ tiếp rồi thao tác ngay tại danh sách. Đổi lại, đặt tác phẩm trước form sửa và nhóm quyền đọc để giảm cuộn.
- CHOICE-03. Với cùng fixture, dải nút di chuyển thường trực chiếm chỗ tên bài. Chọn grip và disclosure theo từng hàng, có hai nút Lên/Xuống và nhóm Bỏ khỏi bộ riêng. Hàng khác giữ chiều ngang cho nhan đề. Phím Escape đóng, focus quay về trigger. Khi di chuyển qua biên trang, theo mục vừa di chuyển. Chỉ App xác nhận mới đổi order. Bản nguồn vẽ snackbar Hoàn tác ở một board; quyết định sản phẩm về Undo chưa có signoff.
- CTA tạo. R3 minh họa viền và leading Add bên phải tiêu đề; AC-02/09 còn quy định Filled giữa cột. Board owner mang hai phương án để đối chiếu cho tới khi có quyết định bằng lời của chủ sản phẩm. Các bề mặt còn lại dùng chung đặc tả.

## Vùng và luồng
| ID | Bề mặt, thứ tự đọc và hành động | State |
|---|---|---|
| DESK-ENTRY | Liên kết quản lý từ Bàn viết đã có, giữ điều hướng và thẻ #819 | owner |
| OWNER | BackLink, H1 focus sau xóa, CTA, form tạo, danh sách chọn, trang tiếp | loading, empty, populated, full read error, cursor cũ |
| DETAIL | Tên bộ, trạng thái, thành viên, form sửa, quyền đọc, vùng xóa riêng | loaded, pending, lỗi ghi, xung đột và dữ liệu mới |
| MEMBERS | Danh sách có thứ tự gồm grip, tên thật hoặc trạng thái không khả dụng, disclosure theo tên bài; pager và picker | đầu/cuối disabled, pending khóa tất cả mutation, giữ trang và focus |
| FORM | Tên, mô tả tùy chọn, lưu. Giữ giá trị/range IME khi reload; mặc định Chỉ mình tôi | create, edit, dirty, validation, pending |
| PICKER | Chỉ tác phẩm thuộc owner chưa có trong bộ trên trang; thêm từng hàng; pager cạnh danh sách | loading, empty theo trang, error, disabled |
| PUBLIC | Tên, mô tả nếu có, số bài đọc được, hàng tác phẩm theo thứ tự đã lọc, link phân trang SSR | 0/1/nhiều, continuation, 404, read error |
| PROFILE | Hàng liên kết trong wrapper #818; tên bộ, mô tả tùy chọn, readable_count | true empty, loaded, paging |
| READER | Sau bài: tên bộ + vị trí + link trước/sau hoặc danh sách bộ liên quan. Bỏ context mất quyền, giữ nội dung đang đọc | first/last/middle, refresh |
| FEEDBACK | Lỗi đọc dùng retry, lỗi ghi giữ input, conflict đọc lại current, mất ACK đối soát cùng intent; xác nhận xóa giữ WorkId | waiting, retry, conflict, destructive confirm |

## Bất biến và đối chiếu
Desktop owner tối đa 48rem, public và Reader dùng reading measure. Tablet giữ một cột. Mobile 320/390 CSS px, chữ 100/150/200%; một vùng trong flow, 0px tràn ngang (dung sai 1px cho rounding). Mọi action ≥44 CSS px ở cả hai trục; dòng dài ngắt được và dấu không cắt. Thứ tự nguồn phục vụ Tab, focus-visible, touch và reduced motion. Nút ở biên không gửi request. Khóa không nhả trước khi đọc thứ tự có thẩm quyền sau ACK; giữ metadata form qua retry. Không gán mô tả/ngày/bìa cho member. Theme theo role Lavender, không đổi hình học. Hướng tới contrast 4.5:1 chữ thường, 3:1 affordance/focus. Geometry CTA phụ thuộc quyết định trên.

## Phạm vi kiểm
Product Web đi từ Bàn viết, Hồ sơ và Reader. Auth dùng App/Identity/PostgreSQL scratch; dữ liệu tổng hợp riêng. Kiểm fresh load, giữ quyền và no-store, retry, hàng đợi, CAS, lost ACK, đầu/cuối và qua trang. So ảnh Chrome trước/sau cùng route/fixture/viewport/theme/text scale. Concept không xác minh runtime. Luật nghiệp vụ theo COL-01..06 và Q1..Q9.

[Source, render và README mapping trên Drive](https://drive.google.com/drive/folders/18kW1wcnxDgpC8sXdnyTPgCc5-yMCb_i4).
