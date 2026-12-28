# Logo Vink · Dấu trích dẫn tím và hồng

Dấu mở ngoặc kép là lời đầu của một câu chuyện. Hai nửa là người viết và người đọc.
Dùng biểu tượng trong suốt trên bề mặt ứng dụng và tab trình duyệt. Biểu tượng đứng riêng
trên màn hình chính và ảnh chia sẻ có nền bo tròn. Không thêm hiệu ứng hoặc đổi màu
theo màu nhấn của giao diện. Các màu dưới đây chỉ thuộc về logo, không phải token.

## Nguồn

Logo vẽ mới cho Vink. Chủ sản phẩm chọn hình và màu ngày 17/12/2026.
[Hồ sơ nguồn](provenance.json) ghi bản thiết kế, số byte, SHA-256 và cách tạo từng tệp.
`cargo xtask verify static repo` ghim hồ sơ này và đối chiếu từng tệp.

| Nơi dùng | Tệp | Màu |
| --- | --- | --- |
| Khám phá, xác thực, Admin, điều hướng CMP, tab trình duyệt | `quote-mark-{light,dark}.svg` | Nền sáng `#4F2C93` và `#C4166A`. Nền tối `#E3D2FF` và `#FF6FAE` |
| Web tương phản cao | `quote-mark-mono.svg` | Mặt nạ dùng màu hệ thống |
| Biểu tượng cài đặt, chia sẻ | `quote-badge.svg`, `quote-badge-{96,192,512}.png` | Nền `#2B1050`, hai nửa `#F0E3FF` và `#FF6FAE` trên cả hai giao diện |
| Icon và màn khởi động Android, iOS | [`packages/ui-system/cmp/launch`](../../../../packages/ui-system/cmp/launch/README.md) | Vẽ lại từ `quote-badge.svg` và `quote-mark-{light,dark}.svg`, được đối chiếu tự động |
| Thêm Vink vào màn hình chính từ trình duyệt | `quote-tile.svg`, `quote-tile-{180,192,512}.png` | Như biểu tượng cài đặt. Nền vuông phủ kín để hệ điều hành tự cắt góc |

Trên `bg-page`, hai nửa đạt tương phản 8,3:1 và 4,8:1 ở giao diện sáng, 13,1:1 và 7,1:1
ở giao diện tối.

## Kết xuất

- [VinkBrandMark](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandMark.kt)
  dùng [hình học](../../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkBrandArtwork.kt)
  và màu của hai SVG trong suốt, khung 512 × 512. Kích thước mặc định là 36 dp.
- Trên Web, logo điều hướng rộng 2,25 rem với vùng bấm tối thiểu 44 px. Logo cạnh tiêu đề
  xác thực rộng 2,5 rem trên màn hình hẹp và 2,75 rem trên desktop.
- Kết xuất PNG 96/192/512 px bằng `@resvg/resvg-js` 2.6.2 với
  `fitTo: {mode: 'width', value: size}` trực tiếp từ `quote-badge.svg`.
  Cùng lệnh đó kết xuất PNG 180/192/512 px từ `quote-tile.svg`.
  Trang SSR và CSR khai báo `/pkg/brand/quote-badge-96.png` để trình thu thập
  dữ liệu truy cập. Ảnh chia sẻ dùng PNG 512 px. Manifest theo giao diện sáng hoặc tối,
  giữ `id: /`, SVG và PNG 192/512 px với `purpose: any`, thêm `quote-tile` 192/512 px với
  `purpose: maskable`. Build chỉ phục vụ SVG, PNG và webmanifest.
- `quote-tile` giữ tỷ lệ của `quote-badge`. Điểm xa nhất của dấu cách tâm 39% cạnh, trong vùng
  an toàn 40% của icon maskable. Trang khai báo bản 180 px bằng `apple-touch-icon`.
- Favicon theo chế độ sáng hoặc tối của trình duyệt, không theo giao diện chọn trong Vink, vì
  thanh tab thuộc về trình duyệt. [appearance.js](../../appearance.js) đổi `quote-mark-light` và
  `quote-mark-dark`. Khi chưa chạy JavaScript, tab dùng bản sáng. Không thay bằng hai thẻ
  `<link media>`: Firefox bỏ qua `media` của favicon và chọn sai bản.
- `theme-color` của trang, `theme_color` và `background_color` của manifest cùng dùng token
  `color.bg-page`: `#efe8f6` khi sáng, `#17121d` khi tối. Đây là nền trang
  Khám phá, trang mở đầu của Web. App Android, iOS dùng `color.surface` theo màn đầu tiên của app.
  Khi chưa chạy JavaScript, màu theo chế độ của máy. Sau đó [appearance.js](../../appearance.js) đổi màu theo giao diện đang hiển thị.
