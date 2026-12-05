# Bộ sưu tập · LayoutSpec R4

`DESIGN_PROPOSED` · #854 · nền `fdcc5d4b`. CTA tạo bộ kế thừa xác nhận ở
[R3.2](web-layout-r3.md). Các ảnh review A/B là mốc nhận diện vấn đề. Hai tệp gốc chưa
đính kèm issue và chưa xác minh SHA của bản chạy trong ảnh.

## Phương án

Cùng thử với “Tuyển tập đầu đời”, “Những cánh chim trời”, 0, 1 và 12 tác phẩm,
tên dài, 1280px/100% và 320px/200%. Danh sách và chi tiết dùng hai địa chỉ trên
cùng route Bàn viết. Tham số bộ cho phép mở lại chi tiết, Back/Forward và giữ
vị trí danh sách. Hai cột rút ngắn thao tác đổi bộ trên desktop nhưng lặp tên ở
hai vùng. Đổi một cột bằng state cục bộ nhẹ hơn nhưng khi tải lại mất bộ đang xem.

Chọn form inline với Lưu và Hủy. Autosave làm khó phân biệt lưu metadata và gửi
duyệt, trong khi dialog cho hai trường làm gián đoạn ngữ cảnh. Chọn disclosure
Tùy chọn theo bộ để các hành động quyền đọc xuất hiện cùng trạng thái đang thấy.
Xóa cần một bước xác nhận riêng. Phản hồi thành công hiện ngắn sau ACK. Lỗi và
thao tác chưa rõ ACK ở lại cùng hành động khôi phục.

## Vùng theo thứ tự đọc

| Vùng | Nội dung và tương tác |
| --- | --- |
| INDEX | Về Bàn viết, H1 Bộ sưu tập và CTA Outlined có Add bên phải H1. Hàng tên và mô tả tùy chọn, cả hàng mở chi tiết. API danh sách owner chỉ cấp hai trường này cùng ID; số tác phẩm và trạng thái lấy từ chi tiết, không đọc từng bộ để dựng danh sách. Form tạo chỉ mở theo CTA. |
| DETAIL | Về Bộ sưu tập, H1 là tên bộ, icon Sửa và Tùy chọn. Mô tả nếu có, rồi số tác phẩm và một dòng quyền đọc/kiểm duyệt. Tên dài xuống dòng trong chiều rộng cột. |
| MEMBERS | Tác phẩm là nội dung chính. Khi trống, icon bookmark, thông báo và nút Thêm tác phẩm. Khi có dữ liệu, nút Thêm tác phẩm ở đầu nhóm và thứ tự bên dưới. Giữ grip, disclosure, phân trang và tên theo WorkId. |
| EDIT | Chỉ mở theo nút Sửa, giữ trường trong DOM trong lúc lưu hoặc đối soát. Lưu và Hủy, focus vào tên khi mở, trả về Sửa khi đóng. Lỗi giữ dữ liệu gõ. |
| OPTIONS | Hành động theo trạng thái yêu cầu duyệt, rút quyền công khai, đọc lại và xóa. Escape đóng disclosure và trả focus. Trước khi xóa, xác nhận việc bỏ bộ cùng thứ tự và báo tác phẩm vẫn còn. |
| FEEDBACK | Loading, không có bộ và không có tác phẩm dùng nội dung riêng. Lỗi đọc giữ retry. Lệnh đã gửi khóa các thao tác khác; retry chưa rõ ACK dùng cùng intent/key/payload. |

Một cột, tối đa 48rem, chữ Be Vietnam Pro và màu Lavender qua token đang dùng;
giữ khoảng cách theo nhóm, bề mặt trang không bọc card. Hàng tác phẩm yên để
nhan đề dễ đọc. Bảo toàn thứ tự Tab, focus-visible và ngắt chữ tiếng Việt. Đo
320/390/834/1280px, hai theme, 100/150/200%, dung sai tràn ngang 1px. Mục tiêu
44px cho tương tác, CTA tạo 48px, tương phản 4.5:1 chữ và 3:1 focus/control.

Xác minh trên Product Web và fixture App/Identity/PostgreSQL scratch. Dữ liệu
mẫu trong bảng thiết kế chỉ dùng để xem bố cục. Quyền đọc, vòng đời tác phẩm,
thứ tự và lọc thành viên công khai theo [COL-01–06](README.md).

[Bản thiết kế R4 chỉnh sửa được và ảnh Light/Dark trên Drive](https://drive.google.com/file/d/1NQOIjXHWp31vjI_rTemXVS5RH9X4e46I/view).
