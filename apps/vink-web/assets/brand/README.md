# Logo Vink · Ngòi bút và vòng mực

Dùng biểu tượng trong suốt trên bề mặt ứng dụng. Biểu tượng đứng riêng trên tab trình
duyệt, màn hình chính và ảnh chia sẻ có nền bo tròn. Không thêm hiệu ứng hoặc đổi màu
theo màu nhấn của giao diện.

## Nguồn

Chủ sản phẩm cung cấp thư mục `vink-logo-pack` ngày 17/12/2026 cho Leptos và CMP.
Các tệp trùng khớp với `vink-logo-pack.zip` cùng tên. [Hồ sơ nguồn](provenance.json)
ghi SHA-256 của ZIP và cách tạo từng tài nguyên. [Bảng đối chiếu](source-manifest.json)
ghim sáu SVG nguyên byte cùng các bản dẫn xuất. Đặt `VINK_BRAND_REFERENCE_ZIP` trỏ đến
ZIP khi chạy `cargo xtask verify static repo` để kiểm tra thêm nguồn gốc.

| Nơi dùng | Tệp | Màu sáng và tối |
| --- | --- | --- |
| Khám phá, xác thực, Admin, điều hướng CMP | `ink-ring-mark-{light,dark}.svg` | Nét `#715D9D` hoặc `#F1EFFD` trên nền trong suốt |
| Web tương phản cao | `ink-ring-mark-mono.svg` | Mặt nạ dùng màu hệ thống |
| Favicon, biểu tượng cài đặt, chia sẻ | `ink-ring-badge-{light,dark}.svg` | Sáng dùng nền `#715D9D` và nét `#F1EFFD`. Tối dùng nền `#2A223D` và nét `#EAE4FF` |
| Favicon trước khi khởi tạo giao diện | `ink-ring-favicon.svg` | Theo hệ điều hành, cùng hai bảng màu có nền |

## Kết xuất

- [VinkBrandMark](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandMark.kt)
  dùng [hình học](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandArtwork.kt)
  từ thuộc tính `d` của bản mono, giữ `evenodd`, khung 512 × 512 và màu từ hai SVG trong suốt.
  Kích thước mặc định là 36 dp.
- Trên Web, logo điều hướng rộng 2,25 rem với vùng bấm tối thiểu 44 px. Logo cạnh tiêu đề
  xác thực rộng 2,5 rem trên màn hình hẹp và 2,75 rem trên desktop.
- Kết xuất PNG 24/32/48/96/192/512 px bằng `@resvg/resvg-js` 2.6.2 với
  `fitTo: {mode: 'width', value: size}` trực tiếp từ SVG có nền của từng giao diện.
  Trang SSR và CSR khai báo `/pkg/brand/ink-ring-badge-light-96.png` để trình thu thập
  dữ liệu truy cập. Ảnh chia sẻ dùng PNG sáng 512 px. Manifest giữ `id: /`, SVG và PNG
  192/512 px với `purpose: any`. Build chỉ phục vụ SVG, PNG và webmanifest.
