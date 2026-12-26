# Chọn và kiểm tra tài nguyên giao diện

Chọn định dạng theo nơi hiển thị. Giữ bản thiết kế, bản gốc và ảnh nghiệm thu trên Drive.
Git giữ tài nguyên chạy thật, hồ sơ nguồn, giấy phép và mã sinh. Khi thay một tệp, kiểm tra
cả nơi đóng gói lẫn nơi gọi, kể cả URL công khai và công cụ chẩn đoán.

| Mục đích | Định dạng và nơi sửa | Nơi sử dụng |
| --- | --- | --- |
| Biểu tượng thao tác | [icons.json](icons.json), vector 24×24. Material giữ Apache-2.0 và commit nguồn. `pen-flight` có quyền và nguồn riêng | Leptos và CMP |
| Mặt nạ biểu tượng | `webStrokeMasks` trong cùng registry, nét tròn 1,8. `check` nét tròn khác hình học của `icons.check` tô đặc | [Tuỳ chọn giao diện](../../../apps/vink-web/style/vink.css), chỉ Web |
| Nhận diện | [Dấu trích dẫn tím và hồng](../../../apps/vink-web/assets/brand/README.md), SVG và PNG 96/192/512 px | Logo, favicon SVG và PNG 96 px, ảnh chia sẻ 512 px, manifest 192/512 px và SVG. CMP dùng hình và màu của SVG trong suốt trong `VinkBrandMark` |
| Avatar | [Danh mục r2, gồm Pilot B và Robot văn chương](../../../infra/cloudflare/production/avatar-catalogue/README.md), WebP VP8 vuông, đục, 128/256 px | URL theo hash của biến thể được chọn hoặc đã ngừng cho chọn |
| Minh hoạ trạng thái trống | [Hồ sơ và nơi gọi](../../../apps/vink-web/assets/empty/README.md), WebP VP8 có alpha hoặc SVG trong component | Web dùng hai WebP và hai minh hoạ SVG. CMP diagnostics đọc cả ba WebP |
| Bìa, thumbnail, ảnh nội dung | [Quy ước ảnh nội dung](content-images.md), WebP lossy từ bản gốc | Web và CMP theo từng kích thước |
| Biểu cảm | [Noto](../../expressions/README.md), SVG tĩnh Apache-2.0 và Lottie JSON CC BY 4.0 | Catalogue biểu cảm, giữ ghi công |
| Phông chữ | [Hồ sơ font](../../../apps/vink-web/assets/fonts/provenance.json), WOFF2 và TTF dẫn xuất, SIL OFL | Web và Preview Desktop. Khi thêm kiểu chữ, ghi giấy phép, dung lượng và độ phủ tiếng Việt |

Khai báo `variant` cho từng mục trong [danh mục icon](icons.json) theo
[đặc tả biểu tượng](../../../docs/design-system/README.md#biểu-tượng).

| `variant` | Cách dùng |
| --- | --- |
| `outlined` | Hình mặc định có nét viền, kể cả các tên nguồn như `bookmark_border`. |
| `single` | Hình duy nhất như dấu kiểm, mũi tên hoặc Đăng nhập. Giữ nguyên khi chọn. |
| `filled` | Bản tô đặc dành cho điều hướng. Trường `outlined` bắt buộc trỏ tới ID nét viền của cùng biểu tượng. |

Mỗi ID chỉ thuộc một cặp. Hai hình phải có đường vẽ khác nhau. Giữ nguồn, giấy phép và
mã băm của từng bản. Chạy `cargo xtask ui-tokens` để sinh lại ánh xạ cho Leptos và CMP.
Khi review, đối chiếu hình thực với `variant` đã khai báo, kể cả khi nguồn chỉ có một hình.

## Đọc hồ sơ nguồn

Mỗi nhóm giữ manifest riêng. Dùng cùng ý nghĩa cho các trường dưới đây, không đổi tên
trường của hồ sơ nhập nguyên byte.

- **Định danh và phiên bản** dùng ID ổn định và revision của nguồn. Cỡ, theme và định dạng là biến thể.
- **Nguồn và quyền** ghi tác giả hoặc kho nguồn, revision, giấy phép hoặc phạm vi được phép.
  Với mask Web, `source` và `revision` trỏ đến CSS trong Git. Chỉ chuyển nguyên nét đã dùng.
- **Hash** phân biệt bản gốc và tệp giao. Với avatar, `master.sha256` thuộc SVG hoặc PNG gốc,
  `variants[].sha256` thuộc từng WebP. Với icon, `sha256` thuộc SVG dựng lại trước khi
  mã hoá URL. Với logo Vink, `xtask` ghim hồ sơ và đối chiếu từng tệp.
- **Dẫn xuất và nơi gọi** ghi cách sinh, codec, kích thước, alpha, số byte khi áp dụng
  và consumer trong manifest hoặc tài liệu bên cạnh. Giữ riêng bằng chứng duyệt thiết kế,
  quyền sử dụng, triển khai và kết quả chạy thử.

## Khi thay đổi

1. Sửa nguồn đúng nhóm. Sau khi sửa icon, chạy `cargo xtask ui-tokens`. Chỉ mask có nơi
   gọi trên Web mới được sinh vào [icon-masks.css](../../../apps/vink-web/style/icon-masks.css).
   Dùng `var(--vk-mask-…)` trong CSS. Minh hoạ nhiều lớp thuộc component riêng.
2. Chạy `cargo xtask verify static tokens` để so đầu ra, `verify static assets` cho
   WebP và Noto, `verify static repo` cho định dạng, brand, font và CSS.
   Trên macOS dùng [local-budget](../../../docs/engineering/local-resource-budget.md).
3. Rà cảnh báo thiếu URL font hoặc biến mask trong CSS trước khi xoá. Đối chiếu ánh xạ URL và mục dùng riêng cho CMP.
   Kiểm tra header không thay thế decode. Dùng [lane avatar](../../../infra/cloudflare/production/avatar-catalogue/README.md)
   và kiểm tra trình duyệt cho kích thước, theme và chế độ tương phản cao khi đổi hình.
