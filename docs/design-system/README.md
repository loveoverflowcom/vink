# Thiết kế Vink — Lavender M3 Expressive

[Các miền](../domains/README.md) sở hữu LayoutSpec của từng tính năng. Thư mục này giữ **đặc tả thiết kế hiện hành bằng chữ**: LayoutSpec, quy tắc trạng thái, copy và
lựa chọn đã chốt. Nó không giữ ảnh, canvas hay bằng chứng chụp màn hình.

[Đối chiếu Web và Compose Multiplatform](cmp-parity.md) mô tả phạm vi, bố cục và giới hạn của từng mẫu.

## Nơi lưu từng loại thông tin

| Thông tin | Owner |
| --- | --- |
| Giá trị màu, chữ, shape, spacing, mật độ, focus, motion | [`packages/ui-system/shared/tokens.json`](../../packages/ui-system/shared/tokens.json); `cargo xtask ui-tokens` sinh CSS/Rust/Kotlin, `--check` bắt drift |
| Component, state, navigation contract dùng chung | [UI system](../../packages/ui-system/README.md), [components](../../packages/ui-system/shared/components.md), [states](../../packages/ui-system/shared/states.md), [navigation](../../packages/ui-system/shared/navigation.md) |
| Font tự host, logo, empty artwork | [fonts](../../apps/vink-web/assets/fonts/README.md), [brand](../../apps/vink-web/assets/brand/README.md), [empty](../../apps/vink-web/assets/empty/README.md) |
| Concept, canvas, ảnh tham chiếu, ảnh trước/sau, visual evidence | Google Drive (thư mục thiết kế Vink). Không sao chép vào Git |
| Mốc thị giác đã được duyệt để review | [Sổ mốc thị giác](visual-anchors.md) |
| Rubric review UI, vòng sửa có điểm dừng | [UX quality](../../.agents/skills/vink-ui-design/references/ux-quality.md) |
| Cách viết LayoutSpec | [vink-layout-spec](../../.agents/skills/vink-layout-spec/SKILL.md) |

Thứ tự ưu tiên: chỉ dẫn hiện tại của người dùng > quyết định mới hơn đúng phạm vi > LayoutSpec còn
hiệu lực. Ảnh tham chiếu không ghi đè quyền của server hay ngữ nghĩa lưu/transport. Khi
`tokens.json` và một tài liệu khác nhau, `tokens.json` là hiện trạng. Lavender là palette riêng của
Vink, không phải thương hiệu Cantos. Trạng thái `DESIGN_PROPOSED` và `NO_APPROVED_REFERENCE` trong
từng LayoutSpec không trở thành phê duyệt chỉ vì code đã merge.

## Nguyên tắc nền

- **Điều hướng:** Khám phá đứng trước Bàn viết (quyết định 31/10/2026). Rail desktop/tablet:
  Khám phá → Bàn viết, Tài khoản ở chân rail; thanh dưới mobile: Khám phá → Bàn viết → Tài khoản,
  thêm Thông báo khi phiên có quyền. `/` vẫn là trang công khai. Shell hiện hành theo
  [LayoutSpec R4.3 §3](application-layout.md#3-shell-rail-và-thanh-dưới) và
  [navigation contract](../../packages/ui-system/shared/navigation.md).
- **Logo:** [Dấu trích dẫn tím và hồng](../../apps/vink-web/assets/brand/README.md). Web và CMP dùng cùng bản trong suốt theo giao diện sáng hoặc tối. Web dùng bản mono trong chế độ tương phản cao.
- **Theme:** Light mặc định; Dark theo `prefers-color-scheme` khi `<html>` không có `data-theme`;
  `data-theme` ghi đè hệ thống ở cả hai chiều. Thành viên đã xác nhận chỉnh màu, chữ Mặc định 100%
  / Lớn 150% và rail tại `/toi` ([Giao diện R1](appearance-preferences.md)); khách theo hệ thống.
  Bootstrap trước CSS đồng bộ manifest.
- **Bề mặt:** nhóm nội dung bằng fill và khoảng cách; viền chỉ cho input, focus và đường phân
  cách. Nền trang, rail và thanh dưới dùng chung `bg-page`; thẻ rời `bg-content`, bo 20, cách 8
  (R4.2). Hướng chữ thoáng, ít khối theo [Lavender R3](lavender-palette.md).
- **Chữ:** UI Be Vietnam Pro 400/500/600; đọc, editor và tiêu đề Literata variable. Văn đọc
  `clamp(1.0625rem, 1rem + 0.25vw, 1.25rem)`, leading 1.85, measure 42rem.
- **Chuyển động:** 160/320 ms; `prefers-reduced-motion` rút chuyển tiếp hữu hạn về 0 và dừng vòng
  lặp tải.
- **Tương phản:** mọi cặp chữ/nền khai báo trong `contrast` của `tokens.json` được generator tính
  lại hai theme và bị từ chối dưới ngưỡng; đây là số học token, không phải chứng nhận WCAG của màn.
- **Chưa kiểm định kỳ:** zoom trình duyệt thật, Safari/Firefox, thiết bị thật, IME hệ điều hành,
  screen reader.

## LayoutSpec hiện hành theo bề mặt

| Bề mặt | Đặc tả |
| --- | --- |
| Bàn viết, Khám phá, rail (đầu mối) | [LayoutSpec R4.3](application-layout.md) · [HOW Bàn viết](../domains/writing/writing-desk-design.md) · [HOW Khám phá](../domains/discovery/discovery-design.md) · [WHY R4.3](application-layout-rationale.md) |
| Bàn viết: danh sách và số liệu | [phân trang server](../domains/writing/desk-pagination-design.md) · [trạng thái và số liệu bản công khai](../domains/writing/author-feedback-design.md) · [Lượt xem r3](../domains/work-views/design.md) · [action surfaces #225](desk-and-discovery-actions.md) · [empty artwork #259](../domains/writing/desk-empty-state.md) · [Select R1.5](select-control.md) |
| Bàn viết: kiểm duyệt | [LayoutSpec R4.4](../domains/moderation/desk-moderation-design.md) |
| Vink Admin (bản nháp Preview) | [LayoutSpec bốn nhóm quản trị](../domains/moderation/admin-layout-spec.md) |
| Product Web: kiểm duyệt tác phẩm (Moderator) | [LayoutSpec R2 · Kiểm duyệt tác phẩm](../domains/moderation/product-moderation-layout.md) · đã duyệt 25/12/2026 |
| Nhãn Bot trên Product Web và CMP Reader | [LayoutSpec r1 · Nhãn Bot](../domains/accounts/bot-label-design.md) · D1 hình thức đã chốt, còn lại `DESIGN_PROPOSED` |
| Ảnh trong Editor, Reader và màn duyệt | [LayoutSpec ảnh R2](../domains/writing/editor-images-layout.md) · [Quyền và vòng đời WR-08](../domains/writing/editor-images.md) · `DESIGN_PROPOSED` |
| Editor | [Editor R4](../domains/writing/editor-layout.md) (bố cục hiện hành) · [lưu hợp nhất #217](../domains/writing/unified-save-design.md) · [Markdown Live Preview, Mục lục, đổi định dạng](../domains/writing/live-preview-design.md) · [selector định dạng #262](../domains/writing/format-picker-design.md) · [mặt viết mobile và tiêu đề dài #193](../domains/writing/editor-reflow.md) · [bộ chọn thẻ](../domains/discovery/tag-selection-design.md) · [vùng Công khai](../domains/publication/author-publication-design.md) |
| Khám phá và Reader | [hàng bài Web và CMP, gồm Bàn viết, r2](../domains/discovery/work-list-design.md) (đích, chưa triển khai) · [đọc công khai](../domains/public-reading/design.md) · [trang thẻ](../domains/discovery/tag-discovery-design.md) · [chip lọc thẻ #260](../domains/discovery/filter-chip-design.md) · [quay lại vị trí #236](../domains/discovery/return-position-design.md) · [Search R5.1](../domains/discovery/search-design.md) · [empty artwork #258](empty-state-artwork.md) |
| Nhận xét | [Thảo luận hai tầng D2T-03](../domains/discussion/discussion-design.md) · [brief gửi bình luận](../domains/discussion/submission-design.md) · [action surfaces #226](reader-and-discussion-actions.md) |
| Thấm và Lưu | [Pen Flight R2](../domains/literary-endorsement/endorsement-animation.md) · [Lưu bài và tab Đã lưu](../domains/saved-works/design.md) |
| Hồ sơ tác giả và Theo dõi | [Social r2](../domains/social-graph/social-profile-design.md) · [Người theo dõi R5](../domains/social-graph/relationship-list-design.md) · [Địa chỉ tác giả #480](../domains/social-graph/author-address-design.md) |
| Tài khoản và Auth | [Đọc gần đây, Đã lưu và Cài đặt (đích #1117)](../domains/accounts/personal-library.md) · [Tài khoản và Chỉnh hồ sơ R5](../domains/accounts/account-profile-design.md) · [Giao diện R1](appearance-preferences.md) · [đăng nhập, đăng ký và Google R3.3](../domains/accounts/google-sign-in-design.md) · [đăng nhập và mật khẩu](../domains/accounts/password-authentication-design.md) · [đăng nhập trong Reader](../domains/accounts/reader-authentication-design.md) · [quên mật khẩu (đề xuất)](../domains/accounts/password-recovery-design.md) · [xóa tài khoản](../domains/accounts/account-deletion-design.md) · [chữ giao diện #585](web-interface-language.md) |
| Thông báo | [Thông báo R4](../domains/notifications/design.md) |
| Điều hướng mobile | [NavigationBar R1](mobile-navigation.md) |
| Trạng thái, phản hồi, thời gian | [trạng thái và phản hồi (UIS-03)](state-and-feedback.md) · [ngày giờ](time-formatting.md) |
| Màn mobile CMP | [Khám phá, Đọc, Bàn viết, Viết, Tài khoản r3](mobile-screens.md) · các lựa chọn ngày 26/12/2026 ghi trong trang, còn lại `DESIGN_PROPOSED` |
| CMP | [interaction foundation](interaction-foundation.md) · [bộ gõ tiếng Việt #1056](vietnamese-ime.md) · [empty artwork diagnostic #261](native-empty-state-artwork.md) |
