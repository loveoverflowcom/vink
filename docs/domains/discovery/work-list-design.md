# Hàng bài ở Khám phá và Bàn viết · Web và CMP

LayoutSpec r2, 26/12/2026 · bộ thiết kế trên Drive: [vink-1346-work-list-r2](https://drive.google.com/drive/folders/1LaDci6-XaPD411aF-PjSuPuBU6RsP3Xh) ·
[canvas Vink Mobile, trang Web](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | [`VDR-DESK-TABS@r1`](../../decisions/signoffs/writing/VDR-DESK-TABS.r1.toml) đã chọn danh sách phẳng cho Khám phá và hồ sơ. Ngày 26/12/2026 chủ sản phẩm muốn dùng khung tablet của CMP cho cả Web. Khung này để tác giả và số liệu ở cuối hàng, khác r1. Cùng ngày chủ sản phẩm muốn Bàn viết theo cùng khung, thao tác ở cuối hàng, icon số liệu to hơn. Tất cả ghi trong [`VDR-DESK-TABS@r2`](../../decisions/proposals/writing/VDR-DESK-TABS.r2.toml), [đã được chủ sản phẩm duyệt ngày 26/12/2026](../../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml) (`PRODUCT_CONFIRMED`). |
| Mốc thị giác | `NO_APPROVED_REFERENCE` |
| Triển khai | Web đã có hàng phẳng ở Khám phá, khung chờ `SkeletonShape::WorkRow` và số liệu `WorkStatsVariant::Quiet` ở hồ sơ ([#1346](https://github.com/loveoverflowcom/vink/issues/1346)). Bàn viết Web dùng `AuthorWorkRow`, bỏ khiên trùng đích với dải báo và gom hai nút lọc, sắp xếp ở tab Đã đăng ([#1371](https://github.com/loveoverflowcom/vink/issues/1371)). Trên CMP, [#1377](https://github.com/loveoverflowcom/vink/pull/1377) đã thêm mẫu Bàn viết có hàng phẳng cho [#1348](https://github.com/loveoverflowcom/vink/issues/1348). Mẫu Khám phá và màn Tìm CMP dùng `WorkRow` và khung chờ `SkeletonShape.WorkRow` ([#1347](https://github.com/loveoverflowcom/vink/issues/1347)), bằng dữ liệu mẫu, chưa nối vào app. |
| Kiểm chứng | CSS chênh lệch đã áp thử lên Khám phá thật (`develop@7296581`, dữ liệu mẫu, Chromium) ở 280, 390, 834 và 1440 px, chữ 100%, 150%, 200%, sáng và tối, kết quả tìm, lọc thẻ và tiêu điểm bàn phím: không tràn ngang, không chồng chữ. Safari, máy thật, trình đọc màn hình và các trang Đang theo dõi, hồ sơ là **NOT_RUN**. Mẫu Khám phá CMP chạy trên Compose Desktop ở 320, 390 và 834 dp, chữ 100% và 200%, sáng và tối: [ExploreScreenTest](../../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview/ExploreScreenTest.kt) kiểm thứ tự đọc, số đo, trạng thái và đường về. Trên iPhone 17 giả lập iOS 26.5, màn mặc định ở chữ 100% và hai trạng thái trống ở chữ 200%, sáng và tối, đã qua. Android, TalkBack và VoiceOver là **NOT_RUN**. Lượt thử dùng cỡ số liệu r2. Bản dựng HTML của Bàn viết đã được xem ở 320, 390 và 768 px, chữ 100%, 150%, 200%, sáng và tối. Xem kết quả trên Bàn viết Web theo từng commit ở [PR #1393](https://github.com/loveoverflowcom/vink/pull/1393). |

Áp dụng cho Tất cả, Đang theo dõi, kết quả tìm tác phẩm, trang thẻ và danh sách tác phẩm của hồ sơ. Hồ sơ trên Web đã phẳng sẵn:
chỉ đưa số liệu về cỡ, màu và mép phải như bảng dưới, không thêm tên tác giả. Bàn viết dùng cùng khung với các khác biệt ở [mục riêng](#bàn-viết). Không áp dụng cho Đã lưu,
Đọc gần đây và bảng Xếp hạng.

## Cây vùng

```text
List #works — chữ thẳng trên bg-page, không thẻ, không bóng
  Item — cách nhau bằng nét 1px outline-variant; hàng đầu không có nét
    Row meta — dạng bài · ngày
    H2 title — liên kết duy nhất tới bài, vùng chạm phủ cả hàng
    Text excerpt — giữ xuống dòng của thơ
    Row foot
      Link author — avatar, tên, nhãn Moderator hoặc Bot khi có
      Group stats — Thấm, Nhận xét, Lượt xem; dẹp sang mép phải
```

Thứ tự trong DOM và cây ngữ nghĩa: nhan đề, dạng bài và ngày, trích đoạn, tác giả, số liệu. Dòng dạng bài chỉ được vẽ lên
trên nhan đề.

## Số đo

Giá trị thuộc [tokens.json](../../../packages/ui-system/shared/tokens.json), không thêm token mới. CMP đọc px là dp, cỡ chữ là sp.
“Rộng” là khi bản thân hàng từ 32rem (512 dp), không theo bề rộng cửa sổ.

| Phần | Hẹp | Rộng |
| --- | --- | --- |
| Cột danh sách | Hết bề ngang, lề 16 | `size.page-column` 48rem, giữ nguyên để thẳng mép với Bàn viết. Tablet CMP: 672 |
| Đệm trên và dưới hàng (hàng đầu: đệm trên 8) | 20 | 24 |
| Nhan đề | `type.card-title` 21/600 | như bên trái |
| Trích đoạn | `type.card-excerpt` 15/1,55 | `type.excerpt` 17/1,6, dài nhất `measure` 42rem |
| Dạng bài, ngày | `type.caption` 13; dạng bài `tertiary` 500, ngày `on-surface-variant` | như bên trái |
| Tác giả | avatar 28, tên `type.label` 14/500 | như bên trái |
| Số liệu | icon 20, số `type.label` 14/400, icon cách số 5, các số cách nhau 14, `on-surface-variant` | như bên trái |

- Dạng bài là chữ thường, không có nền viên. Tím chỉ dành cho nút và liên kết điều hướng.
- Trích đoạn hiện hết phần máy chủ trả, tối đa 4 dòng ([giới hạn 220 ký tự, 4 dòng](../../../services/vink-app/src/domain/document/excerpt.rs)).
- Tác giả và số liệu nằm trong một hàng tự xuống dòng. Thiếu chỗ thì số liệu xuống dưới tác giả và căn phải; hàng hẹp hơn 20rem
  thì căn trái. Tên không bị rút gọn để nhường chỗ cho số.
- Số theo [`VDR-WORK-VIEWS@r6`](../../decisions/signoffs/work-views/VDR-WORK-VIEWS.r6.toml): rút gọn từ 1.000, số 0 chỉ còn icon. Bàn viết giữ số đầy đủ và số 0.
- Vòng focus bao cả hàng, bo 12, lấn ra ngoài mép chữ 8 và không sát dòng dạng bài.

## Bàn viết

```text
Row #draft-tools — chỉ ở Đã đăng
  Search #draft-search — viên riêng, chiếm phần còn lại
  Group — cặp nút nối: Trạng thái · Sắp xếp
List #draft-results — chữ thẳng trên bg-page
  Item
    Row meta — [Chỉ mình tôi | Đã ẩn | …] · thể loại (khi có) · Đăng hoặc Tạo … · Sửa … (khi muộn hơn)
    Link — khi có đích đọc, tên truy cập lấy từ nhan đề
      H3 title
      Text excerpt — tối đa 2 dòng, cho phép bôi đen
    Link hoặc Text review-note — cả dải mở kiểm duyệt khi có đích, dải chỉ báo khác tên giữ dạng chữ
    Row foot
      Group actions — Sửa (khi có nháp), khiên (Web, khi có ngữ cảnh và chưa có dải báo liên kết)
      Group stats — khi bài từng công khai; mép phải
```

Ở “Bản nháp”, danh sách bắt đầu ngay dưới hai tab, mới cập nhật trước. Bỏ nhãn “Chưa có bản công khai”
và biểu tượng đi kèm. Giữ thời gian, trạng thái duyệt và thao tác tương ứng.

Hàng không gắn nhãn “Có bản sửa”, chủ sản phẩm yêu cầu bỏ ngày 28/12/2026. Bản sửa đang chờ hoặc không
được duyệt vẫn đọc ở dải báo.

Khiên và nhãn thời gian có động từ dưới đây được chủ sản phẩm duyệt ngày 28/12/2026 ([#1421](https://github.com/loveoverflowcom/vink/issues/1421)).
Cùng ngày, chủ sản phẩm yêu cầu dòng ngày dẫn bằng ngày đăng hoặc ngày tạo, lần sửa là phụ, và bỏ nhãn “Tính từ” nhìn thấy được.

| Phần | Giá trị |
| --- | --- |
| Đệm hàng | trên 20 (hàng đầu 8), dưới 12; hàng cuối kéo lên 4 vì vùng chạm 48 đã có khoảng trống |
| Trích đoạn | `type.card-excerpt` 15/1,55 ở mọi bề rộng, dài nhất 42rem |
| Sửa | nút chữ, icon 20, `primary`, cao 48; lùi trái 12 để icon thẳng mép với nhan đề |
| Khiên | 48 × 48, icon 20 ở chính giữa, `primary`; không nền, viền hay chấm báo ở mọi trạng thái duyệt; vẫn có nền khi rê, nhấn và vòng focus; sát nút Sửa (khoảng cách 0). Không có Sửa thì icon thẳng mép với nhan đề |
| Dòng ngày | `type.caption` 13; ngày đăng đầu hoặc ngày tạo màu `on-surface`, “· Sửa …” màu `on-surface-variant`; ở cả hai tab, theo [nhãn của Bàn viết](../../design-system/time-formatting.md) |
| Dải báo | cao từ 48, bo 12, icon 20, chữ 14/500, mũi tên ở cuối; nền chờ `secondary-container`, từ chối `tertiary-container`, ẩn `surface-container-high`; dải không có đích thì không có mũi tên |
| Ô tìm (Web) | cao 48, bo 24, icon 22, chữ 15; nền `surface-container-high` khi sáng, `surface-container-low` khi tối |
| Nút trạng thái (Web) | cao 48, góc 24/8/8/24; nền `surface-container-highest` khi sáng, `surface-container-high` khi tối; đang lọc: `primary-container` |
| Nút sắp xếp (Web) | cao 48, góc 8/24/24/8, cách nút trạng thái 2; nền như nút trạng thái lúc chưa lọc; icon `sort` trong [icons.json](../../../packages/ui-system/shared/icons.json) |
| Chữ hai nút | `type.caption` 13/400, `on-surface`; icon 18 `on-surface-variant`; đang lọc: cả chữ và icon `on-primary-container` |

Khi vùng danh sách rộng tối đa 480 px, ô tìm chiếm một hàng, cặp nút chia đều hàng dưới. Chữ lớn thì cặp nút tự xuống dòng.
Thứ tự Tab: nhan đề, dải báo, Sửa, khiên. CMP giữ màn Tìm và bảng Lọc riêng theo [đặc tả mobile](../../design-system/mobile-screens.md#bàn-viết).

## Trạng thái

| Trạng thái | Hiển thị |
| --- | --- |
| Đang tải | Khung chờ theo đúng hình hàng phẳng, không có mặt thẻ |
| Thiếu dạng bài, ngày hoặc trích đoạn | Bỏ hẳn dòng đó |
| Chưa có số liệu, hoặc bản đệm chưa xác nhận | Bỏ nhóm số liệu; tác giả giữ chỗ bên trái |
| Tên rất dài, chữ 200% | Xuống dòng, không cắt nhan đề và tên |
| Đang tìm | Đánh dấu chữ khớp trong nhan đề và tên |

## Tương phản

Tính từ token, trên `bg-page`:

| Cặp | Sáng | Tối |
| --- | --- | --- |
| Chữ chính | 13,61 | 15,33 |
| Ngày, số liệu | 5,79 | 10,99 |
| Dạng bài | 5,23 | 10,61 |
| Vòng focus | 4,98 | 10,83 |

Nét ngăn hàng chỉ đạt 1,31 (sáng) và 2,05 (tối). Nét là trang trí: khoảng cách và nhan đề mới là dấu hiệu tách bài.

## Mã và kiểm thử

- [WorkCardRow](../../../apps/vink-web/src/pages/discovery/work_row.rs) giữ nhan đề trước trong DOM và đặt tác giả trước số liệu.
  [CSS Khám phá](../../../apps/vink-web/style/vink.css) giới hạn các luật hàng phẳng trong `.vk-discovery` vì Đã lưu cũng dùng `.vk-public-row`.
  [Hồ sơ](../../../apps/vink-web/src/pages/handle.rs) dùng cùng biến thể `WorkStatsVariant::Quiet`.
- [LoadingView](../../../packages/ui-system/leptos/src/loading.rs) dùng `SkeletonShape::WorkRow` cho hai danh sách Khám phá.
  [Kiểm thử Khám phá](../../../apps/vink-web/e2e/discovery-smoke.mjs) và [Đang theo dõi](../../../apps/vink-web/e2e/following-feed-smoke.mjs)
  đối chiếu vị trí hàng đầu với khung chờ. [Kiểm thử hồ sơ](../../../apps/vink-web/e2e/author-profile-smoke.mjs) kiểm tra vị trí và cỡ số liệu.
- Bàn viết do `AuthorWorkRow` trong [patterns Web](../../../packages/ui-system/patterns/leptos/src/author_work.rs) và luật `.vk-author-work` phụ trách.
- Mẫu Bàn viết CMP dùng `DeskRow` trong [DeskSample.kt](../../../packages/ui-system/cmp/diagnostics/src/commonMain/kotlin/vink/ui/preview/DeskSample.kt).
  Mẫu `screen.explore` nằm ở [ExploreSample.kt](../../../packages/ui-system/cmp/diagnostics/src/commonMain/kotlin/vink/ui/preview/ExploreSample.kt),
  dựng hàng bằng `WorkRow` trong [WorkRow.kt](../../../packages/ui-system/cmp/patterns/src/commonMain/kotlin/vink/patterns/WorkRow.kt).
  Vùng chạm tên tác giả cao 48 nên lấn vào đệm quanh hàng; khoảng nhìn thấy vẫn theo bảng số đo.
  Màn Tìm là chế độ do Khám phá giữ, không phải route của host: danh sách giữ nguyên vị trí cuộn khi bấm Quay lại,
  từ khóa bỏ khi đóng màn Tìm. Kết quả theo từ khóa đã gửi, không đổi trong lúc bộ gõ đang ghép dấu.
