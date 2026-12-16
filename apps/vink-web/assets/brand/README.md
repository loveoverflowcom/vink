# Logo Vink · Style 6 — Ngòi bút đôi cánh văn chương

Chữ V đại diện cho Việt Ink. Hai cánh sách mở tượng trưng cho người đọc và sự lan tỏa.
Ngòi bút đại diện cho sáng tạo và tiếng nói cá nhân. Biểu tượng vuông dùng màu primary
của [Vink](../../../../packages/ui-system/shared/tokens.json) trên nền trong suốt,
không gradient, viền, bóng hay hiệu ứng phát sáng.

## Nguồn và cách dựng

Chủ sản phẩm cung cấp `vink-style-6.zip` ngày 16/12/2026 cho Web và CMP. ZIP gồm bốn SVG,
trang xem trước và ảnh PNG minh họa. [Hồ sơ nguồn](provenance.json) ghi SHA-256 của ZIP,
tên gốc, số byte, hash và cách tạo từng tệp phục vụ. ZIP không có manifest riêng.
[Bảng đối chiếu](source-manifest.json) ghi nhận bốn SVG nguyên byte và các bản dẫn xuất.
`xtask` ghim SHA-256 của bảng này và ZIP. Có thể đặt `VINK_BRAND_REFERENCE_ZIP` trỏ đến
ZIP khi chạy `cargo xtask verify static repo` để kiểm tra lại cả nguồn.

- `style6-mark-{light,dark,mono}.svg` dùng lần lượt `#6846A5`, `#D4BBFF` và `currentColor`.
  `style6-favicon.svg` là `vink-auto.svg`, tự đổi màu theo hệ điều hành.
- Mỗi PNG 24/32/48/96/192/512 px được kết xuất trực tiếp từ SVG sáng hoặc tối tương ứng
  bằng `@resvg/resvg-js` 2.6.2 với `fitTo: {mode: 'width', value: size}`.
- [VinkBrandMark](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandMark.kt)
  giữ đường nét và quy tắc tô `evenodd` của bản mono, dịch gốc tọa độ thêm (448, 448)
  và lấy màu primary từ theme. Mẫu thanh trên và thanh bên dùng biểu tượng 36 dp.

## Sử dụng trên Web

Logo trong đầu trang Khám phá và trang chọn tên người dùng giữ liên kết trang chủ,
tên tiếp cận và vùng bấm tối thiểu 44 px. Biểu tượng rộng và cao 2,25 rem.
Màn xác thực dùng 2,5 rem trên desktop và 2,25 rem trên mobile. Chế độ tương phản cao
dùng bản mono làm mặt nạ với màu hệ thống. Màn đăng nhập Admin dùng cùng SVG sáng và tối.

HTML trang chủ SSR và CSR khai báo PNG vuông 96 px tại `/pkg/brand/style6-mark-light-96.png`
để trình thu thập dữ liệu truy cập trực tiếp. Favicon SVG và manifest theo tùy chọn sáng,
tối hoặc hệ thống. Manifest giữ `id: /`, biểu tượng SVG và PNG 192/512 px với `purpose: any`.
Ảnh chia sẻ dùng PNG sáng 512 px. Build chỉ phục vụ SVG, PNG và webmanifest.
