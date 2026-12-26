# Hàng bài ở Khám phá · Web và CMP

LayoutSpec r1, 26/12/2026 · bộ thiết kế trên Drive: [vink-1346-work-list-r1](https://drive.google.com/drive/folders/1K-osdVpl73mSiMsACK-a_mzajbqW9J0u) ·
[canvas Vink Mobile, trang Web](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | [`VDR-DESK-TABS@r1`](../../decisions/signoffs/writing/VDR-DESK-TABS.r1.toml) đã chọn danh sách phẳng cho Khám phá và hồ sơ. Ngày 26/12/2026 chủ sản phẩm muốn dùng khung tablet của CMP cho cả Web. Khung này để tác giả và số liệu ở cuối hàng, khác r1, nên ghi thành [`VDR-DESK-TABS@r2`](../../decisions/proposals/writing/VDR-DESK-TABS.r2.toml), đang `PENDING`. |
| Mốc thị giác | `NO_APPROVED_REFERENCE` |
| Triển khai | Chưa có mã: [#1346](https://github.com/loveoverflowcom/vink/issues/1346) cho Web, [#1347](https://github.com/loveoverflowcom/vink/issues/1347) cho CMP. Web đang dùng thẻ rời theo [R4.3 §4](../../design-system/application-layout.md#4-khám-phá); `WorkCard` của CMP đang là mặt nền bo góc. |
| Kiểm chứng | CSS chênh lệch đã áp thử lên Khám phá thật (`develop@7296581`, dữ liệu mẫu, Chromium) ở 280, 390, 834 và 1440 px, chữ 100%, 150%, 200%, sáng và tối, kết quả tìm, lọc thẻ và tiêu điểm bàn phím: không tràn ngang, không chồng chữ. CMP, Safari, máy thật, trình đọc màn hình và các trang Đang theo dõi, hồ sơ là **NOT_RUN**. |

Áp dụng cho Tất cả, Đang theo dõi, kết quả tìm tác phẩm, trang thẻ và danh sách tác phẩm của hồ sơ. Hồ sơ trên Web đã phẳng sẵn:
chỉ đưa số liệu về cỡ, màu và mép phải như bảng dưới, không thêm tên tác giả. Không áp dụng cho Bàn viết (giữ thẻ PA2), Đã lưu,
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
| Số liệu | icon 16, số 13, icon cách số 4, các số cách nhau 12, `on-surface-variant` | như bên trái |

- Dạng bài là chữ thường, không có nền viên. Tím chỉ dành cho nút và liên kết điều hướng.
- Trích đoạn hiện hết phần máy chủ trả, tối đa 4 dòng ([giới hạn 220 ký tự, 4 dòng](../../../services/vink-app/src/domain/document/excerpt.rs)).
- Tác giả và số liệu nằm trong một hàng tự xuống dòng. Thiếu chỗ thì số liệu xuống dưới tác giả và căn phải; hàng hẹp hơn 20rem
  thì căn trái. Tên không bị rút gọn để nhường chỗ cho số.
- Số theo [`VDR-WORK-VIEWS@r6`](../../decisions/signoffs/work-views/VDR-WORK-VIEWS.r6.toml): rút gọn từ 1.000, số 0 chỉ còn icon. Khoảng cách 8/24
  của dòng số ở Bàn viết giữ nguyên.
- Vòng focus bao cả hàng, bo 12, lấn ra ngoài mép chữ 8 và không sát dòng dạng bài.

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

## Việc khi triển khai

- **Web:** `.vk-public-row` trong [vink.css](../../../apps/vink-web/style/vink.css), `WorkCardRow` trong [discovery.rs](../../../apps/vink-web/src/pages/discovery.rs)
  (đưa số liệu ra sau tác giả trong DOM), khung chờ `SkeletonShape::Card` cần một hình phẳng riêng vì Bàn viết và hàng chờ duyệt vẫn dùng thẻ.
  Đã lưu dùng chung lớp `.vk-public-row`, nên giữ các luật mới trong `.vk-discovery`. Hồ sơ nằm ở
  [handle.rs](../../../apps/vink-web/src/pages/handle.rs) với lớp `.vk-profile-work`.
- **Phép kiểm đang khóa kiểu cũ:** [discovery-smoke.mjs](../../../apps/vink-web/e2e/discovery-smoke.mjs) đòi nền `bg-content`, bo 20, khe 8, trích đoạn tối đa 2 dòng, số liệu bên trái
  tác giả, icon 22/20/20. Đổi các ý này theo bảng trên, giữ nguyên các phép kiểm tên đọc, số 0, tràn ngang và tiêu điểm.
- **CMP:** `WorkCard` trong [Patterns.kt](../../../packages/ui-system/cmp/patterns/src/commonMain/kotlin/vink/patterns/Patterns.kt) và mẫu `screen.explore`.
