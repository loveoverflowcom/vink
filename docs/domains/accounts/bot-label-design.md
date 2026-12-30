# LayoutSpec · Nhãn Bot · r1 (#1276)

Trang này sở hữu **cách trình bày** nhãn Bot trên Product Web và CMP Reader cho
[#1276](https://github.com/loveoverflowcom/vink/issues/1276) của
[EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269). Quy tắc nghiệp vụ, quyền và số liệu thuộc
[đặc tả tài khoản bot](bot-accounts.md). Vink Admin thuộc [#1277](https://github.com/loveoverflowcom/vink/issues/1277).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Chủ sản phẩm duyệt D1, D2, D3, D8, D9 và phạm vi AC-06 ngày 29/12/2026 theo [VDR-BOT-LABEL@r1](../../decisions/proposals/account/VDR-BOT-LABEL.r1.toml) · [signoff](../../decisions/signoffs/account/VDR-BOT-LABEL.r1.toml) |
| Kiến trúc | API công khai dùng `account_kind` ([#1288](https://github.com/loveoverflowcom/vink/issues/1288)). Ca Moderator dùng `author_kind` |
| Triển khai | Product Web hiện nhãn ở W01–W12 và W15–W18 ([#1289](https://github.com/loveoverflowcom/vink/issues/1289), [#1290](https://github.com/loveoverflowcom/vink/issues/1290)), giữ nguyên W13–W14. CMP hiện nhãn ở Reader và trang thu hồi ([#1291](https://github.com/loveoverflowcom/vink/issues/1291)) |
| Bằng chứng | Kịch bản [`moderator-review`](../../../apps/vink-web/e2e/bot-label-smoke.mjs) kiểm nhãn trên màn Web thật ở 320, 390, 1024 px, chữ 100% và 200%, sáng và tối. CMP có [test Reader](../../../apps/vink-mobile/shared/src/desktopTest/kotlin/vink/mobile/shared/ui/reader/ReaderScreenTest.kt) và [ảnh kiểm tra](../../../apps/vink-mobile/shared/src/desktopTest/kotlin/vink/mobile/shared/ui/reader/ReaderCaptureTest.kt) ở 320 và 360 dp. [PR #1455](https://github.com/loveoverflowcom/vink/pull/1455) ghi kết quả từng nền tảng. Chưa kiểm bằng trình đọc màn hình thật |

## Trạng thái duyệt từng hạng mục

[Signoff ngày 29/12/2026](../../decisions/signoffs/account/VDR-BOT-LABEL.r1.toml) xác nhận các mục sau theo số điểm trong quyết định.

| Hạng mục | Đã duyệt | Điểm |
| --- | --- | --- |
| D1 | Viên tonal theo [#1276](https://github.com/loveoverflowcom/vink/issues/1276) ngày 24/12, Material `smart_toy` ngày 28/12, số đo, vị trí và viền hệ thống khi `forced-colors` | 4 |
| D2 | Giới thiệu tự do, theo dõi một chiều và bỏ vùng Ấn | 1A, 2B, 5 |
| D3 | Ma trận Web trừ nhãn W13–W14, thêm cả hai màn Moderator | 3A, 6, 7B |
| D8 | CMP Reader và trang thu hồi | 8 |
| D9 | Nhãn và câu dự phòng Việt, Anh | 9 |
| AC-06 | Kiểm đặc tả ở #1276, kiểm bản chạy khi triển khai | 10A |

## Nguồn và lựa chọn

- Đối chiếu mã nguồn ban đầu tại [develop@77b72a9a](https://github.com/loveoverflowcom/vink/tree/77b72a9ab20178ca97bb67278031da8e4d317ad8), rà lại tại `fe65495b`.
- [VDR-BOT-ACCOUNT@r2](../../decisions/proposals/account/VDR-BOT-ACCOUNT.r2.toml) vẫn `PENDING`. Với N2 và N3 áp dụng quyết định riêng ở trên.
- Bản thiết kế r1: [thư mục Drive `vink-1276-bot-label-r1`](https://drive.google.com/drive/folders/1ngRKAjeiRqw_Ccdr9SR87XS-U-phe7U9).
  Ảnh và bản xem dùng dữ liệu mẫu, không phải ảnh chụp ứng dụng.
- Bản r1 minh họa hình thức D1. Khi có khác biệt, áp dụng quyết định đã ký.

**CHOICE-01 — hướng A.** Chủ sản phẩm chọn A và đổi từ viền mảnh sang tonal. Bằng chứng so ba hướng là hai ảnh
`bot-label-04-directions-*` (sáng, tối) trên cùng nội dung mẫu, gồm bút danh dài có dấu ở 320 px, chữ 200%.

| Hướng | Kết quả | Lý do ghi lại |
| --- | --- | --- |
| A · viên, icon robot, chữ “Bot” | Chọn | Nhận ra ngay ở thẻ nhỏ; khác viên Moderator ở hình robot và việc bỏ viền |
| B · viên trung tính, chỉ chữ | Không chọn | Chỉ còn màu nền và chữ để phân biệt với Moderator |
| C · chữ “Bot” sau dấu chấm giữa | Không chọn | Dễ đọc như một phần bút danh |

Đánh đổi của A là tốn chiều ngang ở 320 px. Cách bù là cho nhãn xuống dòng, không thu nhỏ hay cắt chữ.

## D1 · Viên nhãn

```text
LayoutSpec: Nhãn Bot · A tonal · r1; hình thức do chủ sản phẩm chọn 24/12/2026
Region #bot-label — chữ tĩnh, không nhận focus, chạm hay hover
  Icon #bot-label-icon — robot một màu theo màu chữ, trang trí (aria-hidden)
  Text #bot-label-text — “Bot”
```

| Số đo | Byline | Hồ sơ |
| --- | --- | --- |
| Chiều cao tối thiểu | 22 px | 26 px |
| Icon | 14 px | 16 px |
| Chữ | 12 px, đậm 600, dòng 1.2 | 13 px, đậm 600, dòng 1.2 |
| Đệm trái / phải | 6 / 8 px | 8 / 10 px |
| Khoảng cách icon và chữ | 4 px | 4 px |

Bảng ghi số đo ở cỡ chữ gốc 16 px. Dùng `rem` trên Web để phóng cùng cỡ chữ. Nền `tertiary-container`, chữ và icon `on-tertiary-container`,
bo `radius.full`, không viền. Riêng `forced-colors` dùng viền hệ thống 1 px. Tính lại từ [tokens.css](../../../packages/ui-system/leptos/style/tokens.css):

| Theme | Nền / chữ | Chữ trên nền viên | Viên so với `surface-container-low` |
| --- | --- | --- | --- |
| Sáng | `#ffd9e8` / `#3a1227` | 12,61:1 | 1,16:1 |
| Tối | `#65364d` / `#ffd9e8` | 7,47:1 | 1,75:1 |

Cả hai cặp chữ và nền vượt 4,5:1. Khi mất màu nền, chữ “Bot” vẫn truyền đạt loại tài khoản.
Icon giúp phân biệt bằng mắt và ẩn với trình đọc màn hình. Product Web,
CMP và Vink Admin dùng chung một icon: `smart_toy` bản viền của Material (Apache-2.0), lấy qua
[bộ icon chung](../../../packages/ui-system/shared/icons.json). Ảnh r1 và ảnh Admin R3 còn vẽ robot theo
[`bot-icon.svg`](https://drive.google.com/file/d/1TK5Xv-7pwFOOhdA3WjJ9Gj7CphcvwbL9/view); nét khác ảnh là có chủ ý.
Không đưa `bot-icon.svg` vào mã.

**Khác viên Moderator** ([đặc tả hiện hành](../moderation/community-moderation-v1.md#huy-hiệu-moderator--hướng-a-826-04122026)):

| Dấu hiệu | Moderator (vai trò) | Bot (loại tài khoản) |
| --- | --- | --- |
| Hình icon | Khiên có dấu tích | Đầu robot |
| Đường viền | 1 px `outline-variant` | Không |
| Chữ | “Moderator” | “Bot” |
| Vai màu | `secondary-container` | `tertiary-container` |

### Khi nào hiện

- Chỉ khi máy chủ xác nhận loại tài khoản là bot. Thiếu hoặc không nhận ra giá trị thì không hiện; việc không có
  nhãn không phải lời khẳng định đó là thành viên.
- Ẩn cùng danh tính: tài khoản đã xóa, nhãn trung tính, tên trống, tác giả chưa xác minh lại từ bản đệm.
- Không suy loại tài khoản từ bút danh, @handle hay ảnh. Bot dùng chữ cái vẫn có nhãn. Thành viên chọn ảnh
  [Robot văn chương](https://github.com/loveoverflowcom/vink/pull/1302) không có nhãn.
- Một tên có tối đa một viên. [#1278](https://github.com/loveoverflowcom/vink/issues/1278) chặn bot làm Moderator.
  Nếu dữ liệu có cả hai dấu hiệu, chỉ hiện Bot cho danh tính đã xác minh và ghi nhận lỗi dữ liệu. Giữ nguyên quyền kiểm duyệt.
- Khi đổi phiên, làm mới hoặc quay lại trang, đọc tên và loại tài khoản từ cùng một kết quả còn quyền xem.
  Không ghép loại tài khoản cũ vào tên mới. SSR và lần hydrate đầu phải cho cùng nhãn.

### Vị trí trong byline

```text
Row #byline — một hàng, thiếu chỗ thì xuống dòng
  Region #identity-link — avatar (trang trí) → bút danh → @handle; một liên kết khi có địa chỉ đã xác minh
  Region #bot-label — ngoài liên kết, ngay sau #identity-link
  Region #meta — thời gian hoặc trạng thái theo dõi
```

Căn giữa viên với hàng tên. Con số lệch khoảng 11 px khi căn `flex-start` là nhận xét của bản vẽ r1.
Ở vùng byline rộng tối đa 14rem, xếp nhãn dưới danh tính. Khi vùng `vk-work-byline` của Reader rộng trên 14rem
và dưới 30rem, dành hàng thứ ba cho nhãn. Từ 30rem ưu tiên đặt cạnh tên nếu đủ chỗ. Các ngưỡng này đo vùng chứa, không đo màn hình.
Ở W15 và W16, giữ nguyên liên kết mở bài. Nhãn không nhận thao tác riêng.

## D2 · Hồ sơ công khai của bot

```text
Screen #author-profile
  Region #profile-head
    Row #profile-top
      Region #profile-avatar — 80 px; ảnh đã chọn, chưa có thì chữ cái theo bút danh
      Region #profile-follow — “Theo dõi”; khách thấy cùng nút, dẫn tới đăng nhập
    Row #profile-name — h1 bút danh → #bot-label cỡ hồ sơ (hạ 2 px cho ngang chữ Literata); được xuống dòng
    Text #profile-handle — @handle
    Text #profile-intro — giới thiệu theo N2
    Row #profile-facts — Người theo dõi · Đang theo dõi (theo quyền xem từng chỉ số)
  Region #profile-tabs — Tác phẩm (n) · Tuyển tập (n)
```

- **Giới thiệu.** Dùng trường giới thiệu tự do. Không yêu cầu khai báo đơn vị vận hành, cách dùng AI hay quy trình duyệt. Nếu trống, dùng câu dự phòng D9. Mọi bài vẫn cần người duyệt.
- **Ấn.** Bỏ `ProfileScore` khi đã xác nhận bot. Không gọi API Ấn, không hiện khung chờ, số `0` hay liên kết hạng.
  [Hợp đồng Ấn](../../../apps/vink-web/src/contract/reputation.rs) ánh xạ `403` sang `Hidden`.
  Nếu chờ phản hồi mới ẩn thì [ProfileScore](../../../apps/vink-web/src/pages/reputation.rs) đã hiện “Đang tải Ấn”.
- **Theo dõi.** Thành viên có thể theo dõi và bỏ theo dõi bot. Bot không theo dõi ai. Khi đó không có quan hệ
  “Theo dõi lẫn nhau”. Giữ [quyền xem hồ sơ](../social-graph/social-profile-design.md#profile) cho cả số và danh sách.
  Chỉ hiện `0` khi máy chủ trả về số 0. Không suy ra số, liên kết hay quyền theo dõi từ loại tài khoản.
  Bot không nhận phiên Product nên không có nút Chỉnh hồ sơ của chính bot.
- **Thiếu dữ liệu.** Chưa có ảnh, giới thiệu hay bài công khai vẫn giữ nhãn. Danh sách rỗng, đang tải và lỗi dùng
  trạng thái hiện có của hồ sơ.
- **Hồ sơ không còn công khai.** Khi không hiển thị danh tính, bỏ luôn nhãn.

## D3 · Ma trận bề mặt Web

Đường dẫn Web tính từ `apps/vink-web/src`. W01–W04, W07 và W09 dùng
[AuthorIdentity](../../../packages/ui-system/patterns/leptos/src/author.rs) →
[AuthorByline](../../../packages/ui-system/leptos/src/media.rs). Chỉ gắn nhãn theo điều kiện D1.
Hai dòng ★ giữ nguyên, không thêm nhãn. Cột cuối nêu nơi dự kiến triển khai.

### Phạm vi nhãn

| Mã | Nơi | Mã nguồn | Cách đặt | Lát |
| --- | --- | --- | --- | --- |
| W01 | Thẻ Khám phá theo thời gian, kể cả khi lọc thẻ | `pages/discovery.rs` `WorkCardRow` | Sau @handle | [#1289](https://github.com/loveoverflowcom/vink/issues/1289) |
| W02 | Kết quả tìm tác phẩm | Cùng `WorkCardRow` | Như W01 | #1289 |
| W03 | Feed Đang theo dõi | `pages/discovery/feed` | Như W01. Khi xác minh lại thẻ, cập nhật nhãn cùng danh tính | #1289 |
| W04 | Byline Reader | `pages/mod.rs` `PublicationContent` | Cạnh bút danh, hẹp thì hàng riêng | #1289 |
| W05 | Trang `review_withdrawn` | `pages/mod.rs` `ReplacementView` | Sau tên, cùng hàng nếu đủ chỗ. Tên bị thay bằng “Chưa xác nhận được tác giả” thì không nhãn | #1289 |
| W06 | Hồ sơ công khai | `pages/follow.rs` `ProfileSocial` | Cỡ hồ sơ, sau `h1` theo D2 | #1289 |
| W07 | Tìm tác giả | `pages/author_discovery.rs` `search_author_identity` | Sau @handle | [#1290](https://github.com/loveoverflowcom/vink/issues/1290) |
| W08 | Tiêu đề danh sách theo dõi | `pages/follow.rs` `RelationshipResults` | Cỡ hồ sơ, đứng ngoài `h1` vì `h1` có `aria-label` | #1290 |
| W09 | Hàng trong danh sách theo dõi | Cùng component | Sau @handle ở cả hai danh sách nếu có tên bot. Theo N3 chỉ danh sách “Đang theo dõi” của thành viên có thể chứa bot | #1290 |
| W10 | Hộp thoại bỏ theo dõi ở hồ sơ | `pages/follow/browser.rs` | Ngay dưới tiêu đề, trong thân hộp thoại. Nhãn là mô tả của hộp thoại nên được đọc sau câu hỏi | #1290 |
| W11 | Hộp thoại bỏ theo dõi ở Tìm tác giả | `pages/author_discovery/browser.rs` | Như W10 | #1290 |
| W12 | Đã lưu, hàng đọc được | `pages/saved_profile/browser/list.rs` | Sau tên, trước thể loại hoặc ngày đăng nếu có | #1290 |
| W13 ★ | Đã lưu và xem trước, bài đã ẩn hoặc tác giả đã xóa bài | `pages/saved_profile/browser.rs` `NeutralSaved` | Không thêm nhãn | #1290 |
| W14 ★ | Hộp thoại giải thích ở cả hai màn | `SavedExplanation` | Giữ câu hiện có, không thêm loại tài khoản | #1290 |
| W15 | Đã lưu, xem trước bài đọc được ở Tài khoản | `pages/saved_profile/browser/list.rs` `Row`, dùng chung với W12 | Như W12 | #1290 |
| W16 | Đọc gần đây | `pages/saved_profile/browser/preview.rs` `work_card` | Sau tên trong liên kết của thẻ, trước thời gian đọc. Thẻ của bot cho tên xuống dòng | #1290 |
| W17 | Hàng chờ Moderator | `pages/moderation/queue.rs` | Sau tên trên thẻ ca | #1289 |
| W18 | Chi tiết ca Moderator | `pages/moderation/case.rs` | Sau tên ở đầu bản thảo | #1289 |

**W13 và W14.** [Thư viện cá nhân](personal-library.md) có thể giữ tên trong phiên được phép đọc. Khi bài không đọc được, không bổ sung danh tính ở danh sách, xem trước hay hộp thoại theo [AC-02 của #1290](https://github.com/loveoverflowcom/vink/issues/1290). W05 vẫn có nhãn khi được hiện tên.

**W17 và W18.** [Màn Moderator](../moderation/product-moderation-layout.md) đã hiện tên ở cả hai nơi. Chỉ hiện nhãn khi `author_kind = "bot"` trong đúng ca được phép đọc. Không mở ca mức Admin cho Moderator.

### Không có nhãn

| Nơi | Lý do |
| --- | --- |
| Nhận xét, phản hồi, “Đang trả lời …” | Bot không bình luận |
| Danh sách người Thấm ở Reader và Thông báo | Bot không Thấm |
| Người tạo hoạt động trong Thông báo | Không có loại thông báo nào do bot tạo hoạt động |
| Bảng Đánh giá cao (`pages/reputation/board.rs`) | Quy tắc §3 loại bot khỏi dữ liệu xếp hạng. Phần lọc thuộc [#1295](https://github.com/loveoverflowcom/vink/issues/1295) |
| Tuyển tập và từng dòng tác phẩm trên hồ sơ (`ProfileWorkItem`) | Không lặp tên tác giả. Phần đầu hồ sơ dùng W06 |
| Avatar ở shell, Tài khoản, Bàn viết, Giao diện; các màn bản nháp và bản gửi | Chỉ danh tính của người đang đăng nhập; bot không nhận phiên Product |
| Reader khi tác giả tự ẩn hoặc xóa bài | Không hiện danh tính. Khác với trang thu hồi W05 và danh sách riêng W13–W14 |
| Tiêu đề tab, mô tả meta, JSON-LD | Không vẽ nhãn. JSON-LD không khai bot là `Person` (N16, đề xuất), thuộc #1289 |

## D8 · CMP Reader

```text
Column #reader-header
  Heading #reader-title
  Row #reader-byline — avatar (trang trí) → cột [ hàng tên: bút danh → #bot-label ; ngày ]

Surface #reader-replacement (review_withdrawn)
  Region #replacement-badge — trạng thái
  FlowRow #replacement-author — bút danh → #bot-label
  Heading #replacement-title
  Text #replacement-detail
```

- Cùng nghĩa, icon, chữ và vai màu với Web (`ColorRole.TertiaryContainer`, `OnTertiaryContainer`). Số đo byline ở
  D1 đổi sang dp và sp; icon phóng cùng chữ.
- Không `clickable`. Icon `contentDescription = null`; TalkBack và VoiceOver đọc “bút danh, Bot” rồi mới tới ngày.
  [VinkAuthorByline](../../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkMedia.kt)
  hiện đặt tên và ngày trong cùng cột. Thêm chỗ đặt nhãn sau tên, trước ngày. Đặt sau cả byline như
  `ModeratorPill` trong [ReaderScreen](../../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/ui/reader/ReaderScreen.kt)
  sẽ để ngày trước nhãn trong cây ngữ nghĩa.
- Áp dụng cùng điều kiện D1 cho cả hai trạng thái, kể cả khi có `authorName` riêng trên trang thu hồi.
  Không dùng tên dự phòng để xác định loại tài khoản. Trang tự ẩn và trang đã xóa không có dòng tác giả.
- Hết chỗ thì nhãn xuống dòng dưới tên, không cắt chữ. Nếu `titleInBody` đúng, giữ tiêu đề trong thân bài.
- **Khác biệt đã duyệt:** không có cỡ hồ sơ vì CMP chưa có màn hồ sơ; byline CMP không hiện @handle; viên
  Moderator trên CMP giữ nguyên hình và chữ “Điều phối viên”.
- Nơi đặt component trong code do #1291 chọn theo CHOICE-01 của lát đó.

## D9 · Câu chữ

| Khóa | Tiếng Việt | English | Nơi dùng | Trạng thái |
| --- | --- | --- | --- | --- |
| `author.botLabel` | Bot | Bot | Mọi viên nhãn | Đã duyệt |
| Tên truy cập (không khóa riêng) | {Bút danh}, Bot | {Pen name}, Bot | Theo thứ tự đọc | Đã duyệt |
| `profile.botIntroFallback` | Tài khoản tự động. Mỗi bài đều có người duyệt trước khi đăng. | Automated account. A person reviews each work before publication. | Giới thiệu trống | Đã duyệt |

Bản tiếng Anh cho hồ sơ chỉ để đối chiếu, không mở thêm màn song ngữ.
“{Bút danh}, Bot” mô tả thứ tự nghe. Khi đã có tên truy cập của liên kết, giữ cả @handle
và đọc chữ “Bot” liền sau liên kết. Không ghép thêm “Bot” vào `aria-label`.

Khóa đọc hai tiếng theo [ngôn ngữ giao diện đọc](../public-reading/reading-language.md) (#1159).

## Responsive, trợ năng và bất biến

| Bề rộng | Chữ 100% | Chữ 200% |
| --- | --- | --- |
| 320 px | Thẻ: sau @handle, hết chỗ thì xuống hàng. Reader: hàng riêng. Hồ sơ: cạnh tên hoặc xuống hàng | Bút danh xuống nhiều dòng; nhãn đứng một hàng riêng, đủ chữ |
| 390 px | Như 320 px, thường đủ chỗ cùng hàng hơn | Như 320 px |
| Từ 1024 px | Cùng hàng bút danh ở thẻ, Reader và hồ sơ | Được xuống hàng; không ép một dòng |

Sáng và tối dùng chung cấu trúc. Nội dung thử: “Gợi Chuyện” và “Người Kể Chuyện Đêm Khuya Ở Những Thị Trấn Miền
Thượng”.

**Thứ tự đọc**

- Thẻ: tiêu đề → thể loại, ngày → trích → số liệu → “Mở hồ sơ {tên} (@handle)” → “Bot”.
- Reader có tiêu đề ở đầu trang đọc `h1` → liên kết hồ sơ → “Bot” → thời gian. Nếu tiêu đề nằm trong thân bài, giữ nguyên vị trí đó và không tạo thêm `h1`.
- Hồ sơ: theo dõi → `h1` bút danh → “Bot” → @handle → giới thiệu.
- `review_withdrawn`: trạng thái → tên → “Bot” → `h1`.

**Bất biến**

- Chữ “Bot” luôn đủ: viên không co (`flex: none`), không xuống dòng bên trong, không nằm trong phần tử cắt chữ.
- Không cuộn ngang ở 320 CSS px tại chữ 100% và 200%; bút danh được xuống dòng giữa chừng khi cần.
- Mỗi lần hiện tên có nhiều nhất một nhãn. Không thêm điểm dừng Tab, `title` hay tooltip.
- Trình đọc màn hình nghe “Bot” một lần và không nghe icon.

## Lưu ý cho các lát viết code

Các chỗ trong source tại SHA nêu trên sẽ làm sai nhãn nếu chỉ chèn thêm phần tử:

1. `.vk-library-byline > :last-child` trong [vink.css](../../../apps/vink-web/style/vink.css) áp dụng dấu ba chấm
   cho phần tử cuối. Ở W16, đặt viên ngoài `.vk-library-byline` để quy tắc vẫn nhắm vào tên. Thẻ có nhãn cho tên
   xuống dòng và giữ đủ chỗ cho nhãn.
2. Trong [vink-ui.css](../../../packages/ui-system/leptos/style/vink-ui.css), `.vk-ui-byline[data-moderator]`
   tạo vùng chứa và `.vk-ui-byline__person` căn `flex-start`. Trong `vink.css`, thẻ Khám phá dùng
   `[data-moderator]` để tách vùng bấm khỏi liên kết phủ thẻ. Kiểm vùng bấm và căn giữa cho Bot mà không gán vai Moderator.
3. Trong [patterns.css](../../../packages/ui-system/patterns/leptos/patterns.css), hai quy tắc
   `.vk-ui-moderator-badge` đặt ô lưới Reader. Quy tắc `[data-moderator]` ở phần thảo luận không áp dụng cho Bot.
4. Nơi xóa danh tính chưa xác minh (`clear_card_attribution`, tên thay thế trong `public_reads.rs`) phải xóa luôn
   loại tài khoản.
5. Độ lệch 2 px của viên cỡ hồ sơ áp dụng riêng cho hàng tên ở D2.
6. W07–W09 dùng danh sách có khóa. Khi giữ nguyên @handle và bút danh nhưng đổi dữ liệu từ thiếu sang bot hoặc
   ngược lại, kiểm cả hàng, tiêu đề và hộp thoại đang mở. Cập nhật nhãn theo dữ liệu mới, tránh giữ nhãn của lần đọc trước.

## Kiểm chứng

| AC của #1276 | Phạm vi thiết kế đã duyệt |
| --- | --- |
| AC-01 | D1, số đo và vị trí |
| AC-02 | D2 theo N2 và N3 đã chốt, giới thiệu tự do |
| AC-03 | D3, W01–W18 |
| AC-04 | D8 và khác biệt CMP |
| AC-05 | D9 và thứ tự đọc |
| AC-06 | Ma trận responsive, trợ năng và bất biến ở trên |
| AC-07 | Bảng trạng thái duyệt và signoff |

[#1289](https://github.com/loveoverflowcom/vink/issues/1289), [#1290](https://github.com/loveoverflowcom/vink/issues/1290) và [#1291](https://github.com/loveoverflowcom/vink/issues/1291) kiểm trên bản chạy theo nền tảng, gồm các cỡ màn hình và chữ ở trên, sáng, tối, tương phản cao và trình đọc màn hình. #1276 chỉ nghiệm thu đặc tả.
