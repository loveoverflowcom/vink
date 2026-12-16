# Viết bài trực tiếp · #1141

[Quyết định sản phẩm #1141](https://github.com/loveoverflowcom/vink/issues/1141) thay phần chọn định dạng của #262, #409, #1010 và #1106. Đường dẫn cũ được giữ để tra cứu.

## LayoutSpec

```text
Bàn viết · trống hoặc có bài
  #create-draft · Viết bài → Đang tạo… → mặt viết
  Tìm và sắp xếp khi có bài
Mặt viết
  #editor-markdown-toolbar · đề mục, đậm, nghiêng, liên kết
  EditorView · một vùng nhập, Live Preview, H1 tùy chọn
  Mục lục · bên cạnh hoặc trong bảng thu gọn
  Tùy chọn bài viết · thẻ, công khai
```

Nút Viết bài có một điểm Tab. Enter, Space và chạm mở cùng luồng, focus vào nội dung.
Không có mũi tên, nhãn định dạng, phím đổi, khoảng trống dự phòng hay bước xác nhận.
Ở 320px, chữ lớn và sáng/tối vẫn giữ lệnh bàn phím, caret, IME và undo.
Khi lỗi giữ vùng nhập và trạng thái chưa lưu theo [LayoutSpec trình viết](editor-layout.md).
CMP hiện chỉ có đường đọc trong thư viện sản phẩm.
