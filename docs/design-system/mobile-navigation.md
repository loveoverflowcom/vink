# NavigationBar R1 trên Web

Phạm vi [Web #131](https://github.com/loveoverflowcom/vink/issues/131). Căn hàng kế thừa
#88 (PR #89). Mốc thiết kế `NO_APPROVED_REFERENCE`. Tham chiếu
[Flutter NavigationBar](https://api.flutter.dev/flutter/material/NavigationBar-class.html)
cho cấu trúc icon, indicator và nhãn.

## Cấu trúc và quyết định

```text
Thanh dưới · nền phẳng, có safe area
  Các ô bằng nhau · Khám phá → Bàn viết → (Thông báo khi phiên có quyền) → Tài khoản
    Vùng indicator · 64 × 32 CSS px ở các kích thước đã kiểm
      Icon 24 px hoặc AccountAvatar
    Nhãn · hàng riêng, xuống tối đa hai dòng trong ma trận
```

Khi phiên đã xác nhận, đích Tài khoản hiện bút danh của thành viên thay cho nhãn chung,
cả ở thanh dưới lẫn rail mở rộng. Tên dài giữ một dòng và kết thúc bằng dấu ba chấm, nên
không làm rail rộng ra hay làm thanh dưới cao lệch. Tên truy cập của liên kết là
“‹bút danh›, Tài khoản”, chứa đúng phần chữ đang thấy. Rail thu gọn vẫn chỉ hiện avatar.
Khách và lúc chưa rõ phiên giữ nhãn Tài khoản hoặc Đăng nhập. Đây là đề xuất triển khai,
chưa có thiết kế duyệt.

Baseline `f581f87a106d6e39a603a27c0faaed1338598f5f` tô cả liên kết đang chọn. Chọn
wrapper trong [NavItem](../../packages/ui-system/leptos/src/navigation.rs) để dùng cùng
một vùng căn giữa cho SVG và avatar. [CSS dùng chung](../../packages/ui-system/leptos/style/vink-ui.css)
chỉ tạo hộp cho wrapper trong thanh dưới. Rail tiếp tục dùng bố cục inline/stacked theo
container. Khung, lớp phủ và liên kết do host quản lý.

Pill dùng `primary-container`, icon chọn dùng `on-primary-container` và nhãn chọn đọc trên
mặt thanh với `on-surface`. Hover và pressed có lớp màu riêng trong vùng indicator. Vòng
focus bao toàn vùng thao tác. Forced colors vẽ viền hệ thống ở indicator và vòng focus.
Padding dọc của liên kết được giới hạn để giữ nhãn lớn cùng nhịp và thanh dưới 18% chiều
cao viewport trong ma trận cũ. ResizeObserver tiếp tục đo chiều cao thật.

## Bằng chứng

Oracle `cargo xtask verify web --scenario appearance`. Lượt đo của #131: [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/design-system/mobile-navigation.md#kiểm-chứng).
