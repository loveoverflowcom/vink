# Surface R5.1 — Khám phá và Bàn viết

[LayoutSpec R1](search-reputation-r1.md) sở hữu phạm vi và điều hướng Search Khám phá
hiện hành. Tài liệu này giữ nguồn R5.1 cho anatomy SearchField và Bàn viết.

Delta của [#90](https://github.com/loveoverflowcom/vink/issues/90), trên
`develop@6c97917b6a7aa4c51f3b2fe816462c8a0a47fc64` sau PR #93.
[Ảnh R5.1](https://drive.google.com/file/d/1c27wRtdzE7VBk3_AlnMvZ8Nl9MYgwA7w/view)
là concept; không dùng màu, gradient, pixel hoặc dữ liệu tạo sinh làm contract.
R5.1 thay anatomy search R3/R4; giữ placement và hành vi trong
Search R3. Không thay theme authority, backend, editor hay Tôi.

## DecisionMap

| Quyết định | Chọn và lý do | Đánh đổi |
| --- | --- | --- |
| R5.1 cố định | Input một dòng: placeholder/query, label native visually-hidden, kính lúp và clear có điều kiện. Scope ngắn ngoài shell, không info/help trigger. | Nhãn không còn nổi khi gõ; accessible name vẫn tồn tại khi có query. |
| CHOICE-08 | Hàng tonal riêng, gap nhỏ. Tên dài và single-link có ranh giới rõ mà không cần divider hoặc card lồng. | Nhiều mảng nền hơn nhóm chung; giữ padding/title measure của #91. |
| CHOICE-09 | Ánh xạ trực tiếp tier semantic tại component/pattern owner; không thêm alias hoặc palette. | Search dùng field-container, public/draft link dùng surface-container-low, hover container; resume vẫn primary-container. |
| CHOICE-03 | Primitive plain-tooltip nhỏ dùng chung, `TooltipIconButton` tại refresh và preview. | Rail giữ tooltip chuyên biệt nằm ngoài scroll owner; không migrate rail gây regression không cần thiết. |
| CHOICE-04 | `SupportingDetails` native details/summary cho consumer cần detail như #101/#67. | Mở thêm chiều cao trong flow. Không đặt ở search; không yêu cầu Escape/focus-return của overlay. |
| CHOICE-05 | Giữ một inventory thực gần heading/list; bỏ ListEnd dư. Search Khám phá giữ thông báo trợ năng theo #713. | Caps12/100 là tối đa. Desk announce sau 700ms ngừng gõ, bỏ qua composition. |

## Cây vùng và trạng thái

```text
Shell/rail/bottom bar hiện có
  Explore
    native GET / role=search
      SearchField Bar [submit search icon | input q + hidden native label | conditional clear link /]
      Trong danh sách đã tải (help ngoài shell)
    heading hiện có
    collection [một inventory/result status | tonal full-row links có gap]
    writing prompt/context hiện có
  Desk
    heading + create
    resume primary surface + Viết tiếp
    recent heading
    tools [SearchField Bar + scope | native sort | named refresh icon + shared plain tooltip]
    một inventory/result status, không announce mỗi phím/IME composition
    tonal full-row links [full title + version/date | decorative forward arrow]
```

Placeholder chính xác: `Tìm tác phẩm` / `Tìm bản thảo`. Query dài cuộn trong native
input; không shrink font, hard height hay label/hint thứ hai trong bar. Native label
ẩn bằng utility clip1px, không `display:none` hoặc `aria-hidden`. Search thường có
target48, shell min56; vùng text/controls tự tăng theo chữ. Các label khác giữ nguyên.

Màn hẹp và root text200 giữ reflow #91, full title và một link/hàng.
Trong WorkCard hẹp (container ≤18rem), avatar trang trí ẩn để tên
tác giả và ngày dùng toàn bộ measure, tránh bẻ những từ Việt thông thường. Reader
byline ngoài WorkCard không đổi. Tách nền bằng
role hiện hành, không resting border/underline/rim/shadow/gradient. Focus input
tô một shell outline; submit/clear chỉ tô target đang focus. Forced-colors giữ
system outline cho field/search cần phân biệt; không reset outline toàn cục.

Public query chỉ áp dụng bằng GET/Enter và đi theo URL/reader return. Desk query
chỉ ở local memory; sort, resume, create, uncertain/retry và last-success giữ nguyên.
Empty dataset, no-result, unavailable và refresh-failed có trạng thái riêng. No-result
không tự announce thêm ngoài status kết quả. Plain tooltip chỉ chứa text, hover/focus
persistent, Escape đóng riêng nó và giữ focus. Native supporting details giữ toggle/focus
bàn phím và khả năng no-JS. Không giấu warning, blocker hay unsaved state trong detail.

## Delta Khám phá #621

[#621](https://github.com/loveoverflowcom/vink/issues/621) chọn anatomy từ [preview R5](https://drive.google.com/file/d/1IDM3FWKPYF_LhwnIQZ4mNRa8z2LNZKPt/view).
Bản chạy dùng `SearchField::Bar` sẵn có: nền field tonal và bán kính full từ UI System.
Dock đã hydrate có nút Back, input Be Vietnam Pro regular một dòng, và link X khi có chữ
hoặc khi q vẫn đang áp dụng. Mode Tác giả dùng cùng dock. Trang thẻ và HTML trước hydrate dùng
submit icon native. Các đích icon cân bằng quanh ô nhập, giữ target 48 CSS px, min-height 56 px,
và mỗi lần chỉ báo focus ở shell của input hoặc ở đích icon. Forced colors dùng viền hệ thống.

Query miss dùng WebP NoResults trong `EmptyState`. Từ [#713](https://github.com/loveoverflowcom/vink/issues/713),
một status chứa tiêu đề theo phạm vi và dòng “Thử một từ khóa khác.” Khi dùng snapshot
cũ, status báo đó là bản đã tải. Ba chip giữ q khi chuyển phạm vi. X trong trường
là thao tác xóa q và cursor, giữ tag. Native href hoạt động trước hydrate. Hành động “Bỏ lọc thẻ”
xử lý điều kiện lọc riêng. Trang kế rỗng, thẻ không khả dụng, corpus rỗng và lỗi tải có trạng thái riêng.

### Delta #851

[#851](https://github.com/loveoverflowcom/vink/issues/851): dock thay header duyệt (#717) nên nhận
khoảng đệm trên 16 CSS px như header (`min(--vk-space-4, 16px)`, không phình theo cỡ chữ),
khi mở qua nút tìm hoặc URL trực tiếp.
Hành động Theo dõi ở hàng tác giả (Search Tất cả, Tác giả, gợi ý) giữ một cột ổn định: độ rộng
theo nhãn dài nhất “✓ Đang theo dõi” ở mọi trạng thái, kể cả khi đang gửi hoặc đối chiếu.
Nút “+ Theo dõi” dùng nền nhẹ. Nút “✓ Đang theo dõi” có viền và mở [xác nhận bỏ theo dõi](../social-graph/social-profile-design.md#following-search-confirm).
Vùng chạm tối thiểu 44px. Ghi chú pending ngắn chỉ nằm trong mô tả trợ năng; ACK thành công chỉ được announce qua
một live region bền của hàng. Lỗi và trạng thái đối chiếu vẫn hiện cạnh nút để thử lại.

Điều kiện hiện mode và URL trực tiếp Đang theo dõi (#704) thuộc [LayoutSpec Khám phá](../../design-system/application-layout.md#4-khám-phá).

## Owners và consumer tiếp theo

- `field.rs` / `vink-ui.css`: single-row Bar, hidden native label và ListEnd không rule.
- `support.rs` / `action.rs` / `vink-ui.css`: PlainTooltip, TooltipIconButton,
  SupportingDetails; exports qua `vink_ui`. ID trigger ổn định; tooltip ID `{id}-tooltip`.
- `pages/mod.rs`, `pages/desk.rs`, app CSS: scope/count, query status và list gaps.
- `vink-patterns`: tonal WorkCard/DraftRow, bỏ nhãn mở lặp; full-title/single-link còn nguyên.
- Leptos preview dùng cùng primitives. CMP không đổi API/style, chưa có Bar/support parity;
  không coi Web runtime là nghiệm thu native. #101/#67 dùng shared API này, không tạo framework mới.

