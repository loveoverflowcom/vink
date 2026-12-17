# Empty artwork Web — R1, #258

## Chọn minh hoạ theo ngữ cảnh

[Danh mục ảnh](../../apps/vink-web/assets/empty/README.md) ghi nguồn và vai trò của từng hình.
`EmptyArtwork` giữ WebP cho cảnh có nhiều sắc độ khi tìm không khớp và lần đầu vào Bàn viết.
Các cảnh nét đơn sắc dùng SVG nội tuyến theo màu giao diện. Ảnh chỉ trang trí, ẩn với công nghệ
hỗ trợ. Câu mô tả, tiêu đề và thao tác vẫn là HTML. Lỗi, yêu cầu đăng nhập và nội dung không
khả dụng giữ cách trình bày riêng.

- SVG lớn rộng tối đa 160 px, dưới 760 px còn 128 px. Vùng `region` giữ hình lớn trong luồng
  của mục, kể cả Đã lưu, chi tiết bộ sưu tập rỗng và bảng xếp hạng.
- Vùng `compact` như Nhận xét, hộp thoại và hộp thư thu gọn dùng SVG tối đa 96 px.
  Hai hàng xem trước ở [Tài khoản](../domains/accounts/personal-library.md) dùng khung vuông 40 px.
- Khi danh sách chỉ hết trang, giữ điều hướng phân trang. Chi tiết bộ sưu tập chỉ hiện hình khi
  trang đầu không còn cursor tiếp, không có dòng và số tác phẩm đọc được bằng 0.

## Khám phá

Hướng theo [issue #258](https://github.com/loveoverflowcom/vink/issues/258) và ZIP đã pin trong
[asset owner](../../apps/vink-web/assets/empty/README.md); trình bày trước code ngày 16/11/2026.
Baseline `develop@f1b46703ae3329ee7cd11fb06db3f8157a31e5b9`.
Scope UX-01/02, TAG-PR-06. Artwork là concept/design candidate, **NO_APPROVED_REFERENCE**.
Không thay PRD, lifecycle/Quint, fonts/token chung, editor hoặc Desk. #259 tái dùng composition;
#261 là diagnostic CMP riêng, không được suy runtime/native parity từ Web.

```text
Screen #explore — tìm tác phẩm công khai / trang thẻ
  Region #explore-heading — H1 văn học và ngữ cảnh thẻ hiện hữu
  Region #public-search — GET q, tag; input owner hiện hữu
  Region #applied-filters — draft-vs-applied, Apply, bỏ thẻ
  Region #community-stream — aria-label="Tác phẩm khám phá", tabindex=-1
    EmptyState — chỉ nhánh successful empty hợp lệ
      SVG trang viết khi kho trống, aria-hidden=true. Tìm không khớp dùng WebP 512×427, alt="", decoding=async
      State sentence — một polite result status
      Recovery actions — href thật; bỏ q/tag luôn reset cursor
    Pagination — next_cursor và link về trang đầu hiện hữu
```

Hierarchy: không heading “Kết quả”, H3, đoạn giải thích hay count 0 lặp lại. Nonempty vẫn có
“N tác phẩm”, danh sách và phân trang; không suy N là tổng thư viện.
Image → câu → actions; app background, không nested panel/hero/border/glow. UI font hiện hữu
400, body 1rem/1.6 theo body tokens hiện hữu, semantic `on-surface-variant`. Spacing theo token hiện hành.
Ảnh `min(240px, 100%)`; viewport <760px là `min(192px, 100%)`, height auto + ratio/intrinsic size.
200% chỉ tăng chữ và spacing theo token, không nhân đôi artwork. Cột/controls wrap tự nhiên,
cuộn theo trang và giữ bottom inset của shell; không overlay/cuộn riêng mới.
Vị trí (audit 17/11/2026): cụm ảnh → câu → actions nằm giữa vùng trống còn lại dưới search/bộ lọc
và trên đáy vùng nội dung `.vk-main` (đã trừ rail, top bar, bottom nav), không căn theo `100vh`.
Chỉ màn đang có `.vk-empty-state` mới thành chuỗi flex cột; nội dung cao hơn viewport thì về căn
trên và cuộn theo trang. Nav phân trang rỗng không chiếm margin trong nhánh này.
Một transparent file/theme, explicit theme thắng OS như shell hiện hữu. Forced colors có thể
ẩn decoration nhưng giữ đúng không gian để không nhảy layout; HTML nghĩa/actions luôn tồn tại.

| Fact từ owner hiện hữu | Hiển thị |
| --- | --- |
| Unfiltered head rỗng, không continuation | `NoPublicWorks`, “Chưa có tác phẩm công khai.”, link Bàn viết |
| q/tag hợp lệ, không match | `NoResults`, “Chưa có tác phẩm phù hợp.”, bỏ q/thẻ |
| Cursor page rỗng hoặc có next_cursor | `NoResults`, câu riêng về trang; giữ next/first, không nói corpus rỗng |
| Thẻ not_found/retired | Giải thích header + status/recovery đúng thẻ; không artwork empty |
| Loading / failed initial / invalid input/cursor / removed | Nhánh loading/error/alert hiện hữu; không artwork |
| Retained successful empty đang refresh/thất bại refresh | Giữ empty cùng aria-busy/cảnh báo bản đã tải từ owner; không xóa freshness facts |

Interaction: gõ/chọn thẻ chỉ đổi buffer/draft; submit GET/Apply mới commit URL. Không remount input
khi dữ liệu về; input/IME/request owner giữ nguyên. Submit thành công focus landmark có tên và
focus-visible ở frame sau intent submit, khi scope mới đã mount (có thể còn loading).
Intent focus bị hủy nếu query/focus/caret đã đổi trước frame đó. Kết quả đến sau không dời
focus/caret của query đang gõ tiếp; submit lại cùng query vẫn tới
landmark. Reader return giữ anchor hàng, hàng mất focus landmark. Không focus target ẩn.
Keyboard/native links luôn dùng được trước hydration, khi JS/ảnh bị chặn hoặc decode lỗi.
Không JS error handler, retry loop hoặc chỉ dẫn nghĩa nằm trong ảnh. Không aria-hide nhóm actions.

CHOICE-01 A: composition app-private vì `StatePanel` hiện bắt buộc symbol + heading + explanation;
không đổi defaults của primitive hoặc consumer khác để bỏ stack này.
CHOICE-02 A: ordinary `<img decoding="async">`, chỉ mount trong settled-empty, không lazy/preload/
fetchpriority. Network/decode được kiểm bằng scenario thật; không công bố latency gain khi chưa đo.

So sánh cùng q/tag/state, viewport 320/390/834/1440 × light/dark × text100/200. 100% là mục tiêu
bố cục; 200% là reflow/accessibility. Cần mở ảnh trước/sau, đo art/overflow/type/order, contrast,
kiểm focus/GET riêng. OS IME, named screen reader và thiết bị thật là boundary riêng.

## Hồ sơ công khai (#587)

Trang `/@handle` dùng SVG trang viết cho Tác phẩm và chồng sách cho Bộ sưu tập.
Vùng Tác phẩm chỉ dùng `EmptyState region` khi trang đầu rỗng, không cursor và không `next_cursor`, hoặc khi thiếu `publications` và
`has_public_works=false`. Biểu tượng chỉ để trang trí. Không thêm thao tác.
Giữ thông báo trong luồng của từng mục, cùng trục với tiêu đề, không thêm thẻ hay viền.
Chuỗi
`.vk-main:has(...)` loại `--region` như `--compact` vì một state full-size sẽ biến `.vk-main` thành
flex cột và làm `.vk-author-public` (có `margin-inline: auto`) co theo nội dung. Trang continuation
rỗng, restart, lỗi đọc danh sách và 404/410/503 không có artwork.
