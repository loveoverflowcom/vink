# Bàn viết — empty artwork R1, #259

LayoutSpec kế thừa [R1 #258](../../design-system/empty-state-artwork.md) và issue #259, trên
`develop@997bb2f5662a6417eebf9bc2d1d3891f925b48a0`. Artwork vẫn là design candidate,
**NO_APPROVED_REFERENCE**. Chỉ đổi empty slot trong Desk index; Editor, API, read/create
lifecycle, font/token và composition dùng chung giữ owner hiện hành.

```text
Screen #desk — Bàn viết riêng
  Region #heading — Bàn viết và Bộ sưu tập
  Region #drafts — Tác phẩm của bạn
    Thanh tài khoản và Viết ngay dưới tiêu đề khi đã tải được danh sách, kể cả khi chưa có tác phẩm
    Tab Đã đăng và Bản nháp khi có tác phẩm
    Region .vk-draft-controls — tìm kiếm, trạng thái, sắp xếp khi áp dụng
    EmptyState — hình minh hoạ và một câu, không thêm tiêu đề
      draft-empty — WebP FirstDraft · Chưa có tác phẩm nào.
      desk-tab-empty — SVG NoPublicWorks · Chưa có tác phẩm đã đăng. / Chưa có bản nháp nào.
        Nút xem các tác phẩm ở tab còn lại kèm số lượng
      draft-no-results — WebP NoResults · Thử đổi tên tìm kiếm hoặc trạng thái.
        Nút Xem tất cả tác phẩm
    Region #draft-results / #draft-continuation — giữ danh sách, phân trang và thử lại
```

Chỉ hiện trạng thái chưa có tác phẩm khi tải thành công trang đầu không áp dụng bộ lọc, cả hai tab đều
trống và không có trang sau. Giữ đúng một nút Viết, mở vùng soạn cục bộ. Không tạo nháp
khi mở trang. Khi tải lại, giữ dấu hiệu dữ liệu cũ hoặc lỗi nếu có.

Căn giữa hình và câu trong phần còn lại dưới các điều khiển. Khi phóng chữ, cho câu
xuống dòng và cuộn theo trang. Thanh tài khoản không di chuyển vào cụm này.

Giữ ô tìm kiếm, chữ đang gõ, vị trí con trỏ và kết quả rỗng trong lúc tải lại cùng truy vấn.
Khi xoá bộ lọc, chờ kết quả mới trước khi kết luận chưa có tác phẩm. Mô tả riêng tư vẫn
gắn với vùng danh sách. Chỉ `#draft-scope` thông báo số kết quả.

Hình WebP rộng 192 px dưới 760 px và 240 px trên màn hình lớn. SVG rộng tương ứng
128 px và 160 px. Các hình đều mang tính trang trí. Khi không tải được hình, câu thông
báo và hành động vẫn đọc và dùng được.

Kiểm tra ở 320, 390, 834 và 1440 px, giao diện sáng và tối. Khi tăng cỡ chữ tới 200%,
kiểm tra tràn ngang, thứ tự Tab và khả năng cuộn tới hành động phía trên thanh điều hướng.
