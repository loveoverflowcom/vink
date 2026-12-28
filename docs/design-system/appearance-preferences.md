# Giao diện R1 — trang Tôi (#209, cập nhật bởi #413)

> [Đích Web #1117](../domains/accounts/personal-library.md) chuyển nhóm Giao diện vào Tài khoản → Cài đặt. Giữ cách áp dụng, phạm vi lưu trên thiết bị và điều kiện phiên của R1 bên dưới.
> Mobile CMP theo cỡ chữ hệ thống và không có mục Cỡ chữ ([màn mobile](mobile-screens.md#cỡ-chữ), 26/12/2026).

Phạm vi UX-01 và thao tác đổi giao diện (WR-01/WR-02).
[#209](https://github.com/loveoverflowcom/vink/issues/209) tiếp nối
dialog editor R1 (#208) trên nền `develop@ef7da9d1981ef9c0864af8d9c26a8c5b6d919aa3`.
[Concept](https://drive.google.com/file/d/12I8UnUh5dAVloglTfpavfIF5pOFn-Pof/view) và
[LayoutSpec nguồn](https://drive.google.com/file/d/1T25IrfdL3pjWoQekdkXKB_OuIs7tslYO/view)
là tham chiếu ứng viên lịch sử của `#209`. Fidelity `NO_APPROVED_REFERENCE`.

## Giao diện thành viên (#413, #576)

[Issue #413](https://github.com/loveoverflowcom/vink/issues/413) dời Giao diện khỏi rail
và giữ hai mức chữ: Mặc định 100% và Lớn 125% ([#1178](https://github.com/loveoverflowcom/vink/pull/1178)). Từ [#576](https://github.com/loveoverflowcom/vink/issues/576),
chỉ thành viên đã được xác nhận Active thấy vùng này. Các form khách, bút danh, sign-in đóng
và auth theo ngữ cảnh tiếp tục hiển thị các tác vụ của chúng. Rail thu/mở theo ngữ cảnh và thao
tác tạm thời trong tài liệu đang mở. Khách dùng màu hệ thống và chữ 100%.

```text
/settings (thành viên có phiên Active đã xác nhận)
  Giao diện (#page-appearance)
    Chế độ màu (#page-theme-trigger) → Cỡ chữ (#page-text-trigger: Mặc định 100% | Lớn 125%)
    → Thanh điều hướng (#page-rail-trigger, từ 760 px)
```

Khung đầu SSR và CSR dùng mặc định. Sau lần kiểm phiên thành công, ứng dụng đọc tùy chọn
theo principal hiện tại trên thiết bị. Khóa lưu dùng SHA-256 của principal mờ; giá trị gồm
màu, cỡ chữ hoặc rail. Các giá trị dùng chung trước #576 chưa biết chủ nên được giữ nguyên
trong storage và bỏ qua. Giá trị cũ `150` hoặc `200` có scope hợp lệ được đọc là Lớn 125%.
Sau lỗi đọc phiên hoặc tín hiệu đổi cookie, tùy chọn mặc định được áp dụng cho tới khi
có xác nhận mới. Nếu storage bị chặn, lựa chọn vẫn áp dụng trong tài liệu đang mở.

Từ 28/12/2026 mỗi tùy chọn là một hàng trong [Cài đặt R5](../domains/accounts/personal-library.md#cài-đặt), thay dãy ô chọn của
[#602](https://github.com/loveoverflowcom/vink/issues/602). Hàng gồm biểu tượng, tên và giá trị đang dùng kèm mũi tên. Bấm bất kỳ đâu trên hàng
để mở bảng chọn (`Menu` một lựa chọn), mục đang dùng có dấu tick và nhận focus. Chọn xong áp dụng ngay, đóng bảng và trả focus về hàng.
Nút đọc “Chế độ màu: Hệ thống”. Enter, Space hoặc phím mũi tên mở bảng, mũi tên di chuyển mà chưa đổi giá trị, Escape đóng.
Dưới 760 px không có rail nên hàng Thanh điều hướng ẩn, giá trị đã lưu giữ nguyên.

## Kiểm chứng Web hiện hành

Kiểm các hàng và bảng chọn tại `/settings` ở 320/390/834/1440 CSS px, sáng/tối, dùng Tab, Arrow, Enter, Escape và kiểm AX.
Kiểm tài liệu trước hydration, sau xác nhận thành viên, khi thoát, khi đọc phiên thất bại và
khi đổi giữa hai principal. Kiểm rail nhấn tạm thời và điều hướng Bàn viết qua guard hiện có.
Ca stress cỡ chữ gốc 200% có metadata `dom-override-geometry-only` và tách khỏi browser zoom.
[Coverage Web](../engineering/feature-map.md#hành-trình-trên-web) ·
[Shell R4.3](application-layout.md#3-shell-rail-và-thanh-dưới).

Panel và trang Tôi trước #413: [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/design-system/appearance-preferences.md#lịch-sử-panel-và-trang-tôi-trước-413).
