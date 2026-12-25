# LayoutSpec · Nhãn Bot · r1 (#1276)

Trang này sở hữu **cách trình bày** nhãn Bot trên Product Web và CMP Reader cho
[#1276](https://github.com/loveoverflowcom/vink/issues/1276) của
[EPIC #1269](https://github.com/loveoverflowcom/vink/issues/1269). Quy tắc nghiệp vụ, quyền và số liệu thuộc
[đặc tả tài khoản bot](bot-accounts.md). Vink Admin thuộc [#1277](https://github.com/loveoverflowcom/vink/issues/1277).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | D1 (hình thức viên nhãn) chủ sản phẩm chốt ngày 24/12/2026. D2, D3, D8, D9 `DESIGN_PROPOSED` |
| Kiến trúc | Không đổi ranh giới. Nhãn dựa trên loại tài khoản `account_kind` mà [#1288](https://github.com/loveoverflowcom/vink/issues/1288) dự định thêm vào API |
| Triển khai | Chỉ có phần tử Web `BotBadge` và icon `bot` theo D1, chưa nơi sản phẩm nào gọi. Mọi bề mặt ở D2, D3, D8 `NOT_IMPLEMENTED` |
| Bằng chứng | Đối chiếu tĩnh và test render của `BotBadge`. Chưa thử trên app thật, trình đọc màn hình hay thiết bị |

## Trạng thái duyệt từng hạng mục

| Hạng mục | Trạng thái | Nguồn xác nhận |
| --- | --- | --- |
| D1 · viên tonal `tertiary-container` không viền, icon robot một màu, chữ “Bot” | **Chốt** 24/12/2026 | Mục “Thiết kế nhãn Bot r1” của #1276; README của bản r1 trên Drive |
| D1 · số đo, vị trí, căn hàng | `DESIGN_PROPOSED` | Lấy theo bản vẽ r1, chưa có lời duyệt riêng |
| D2 · hồ sơ công khai của bot | `DESIGN_PROPOSED` | Chưa có. Câu giới thiệu và đơn vị vận hành chờ N2 |
| D3 · ma trận bề mặt | `DESIGN_PROPOSED` | Chưa có |
| D8 · CMP Reader | `DESIGN_PROPOSED` | Chưa có. [#1291](https://github.com/loveoverflowcom/vink/issues/1291) không viết UI trước khi duyệt |
| D9 · câu chữ | `DESIGN_PROPOSED` | Chưa có. Chữ “Bot” nằm trong D1, xem [điểm chờ 1](#điểm-chờ-chủ-sản-phẩm) |

## Nguồn và lựa chọn

- Đối chiếu source tại `develop@9ed72ad60bb2978f429d00407faa6afe7860f5d0`.
- Bản thiết kế r1: [thư mục Drive `vink-1276-bot-label-r1`](https://drive.google.com/drive/folders/1ngRKAjeiRqw_Ccdr9SR87XS-U-phe7U9).
  Ảnh và bản xem dùng dữ liệu mẫu, không phải ảnh chụp ứng dụng.
- Mốc fidelity: D1 theo bản r1. Các hạng mục khác là `NO_APPROVED_REFERENCE`.

**CHOICE-01 — hướng A.** Chủ sản phẩm chọn A và đổi từ viền mảnh sang tonal. Bằng chứng so ba hướng là hai ảnh
`bot-label-04-directions-*` (sáng, tối) trên cùng nội dung mẫu, gồm bút danh dài có dấu ở 320 px, chữ 200%.

| Hướng | Kết quả | Lý do ghi lại |
| --- | --- | --- |
| A · viên, icon robot, chữ “Bot” | Chọn | Nhận ra ngay ở thẻ nhỏ; khác viên Moderator bằng hình icon và đường viền |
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

Kích thước ghi theo `rem` để phóng cùng cỡ chữ. Nền `tertiary-container`, chữ và icon `on-tertiary-container`,
bo `radius.full`, không viền. Tính lại từ [tokens.css](../../../packages/ui-system/leptos/style/tokens.css):

| Theme | Nền / chữ | Chữ trên nền viên | Viên so với `surface-container-low` |
| --- | --- | --- | --- |
| Sáng | `#ffd9e8` / `#3a1227` | 12,61:1 | 1,16:1 |
| Tối | `#65364d` / `#ffd9e8` | 7,47:1 | 1,75:1 |

Ranh giới viên mờ so với thẻ, nên **chữ và icon mang nghĩa**, không dựa vào màu nền. Icon là
[`bot-icon.svg`](https://drive.google.com/file/d/1TK5Xv-7pwFOOhdA3WjJ9Gj7CphcvwbL9/view), đăng ký thành `bot` trong
[`icons.json`](../../../packages/ui-system/shared/icons.json).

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
- Không phụ thuộc ảnh đại diện. Bot dùng ảnh chữ cái vẫn có nhãn; thành viên chọn ảnh
  [Robot văn chương](https://github.com/loveoverflowcom/vink/pull/1302) không có nhãn.
- Một tên không mang hai viên. Lát [#1278](https://github.com/loveoverflowcom/vink/issues/1278) chặn bot làm
  Moderator; nếu dữ liệu vẫn trả cả hai, chỉ hiện Bot để tài khoản tự động không trông như người quản trị.

### Vị trí trong byline

```text
Row #byline — một hàng, thiếu chỗ thì xuống dòng
  Region #identity-link — avatar (trang trí) → bút danh → @handle; một liên kết khi có địa chỉ đã xác minh
  Region #bot-label — ngoài liên kết, ngay sau #identity-link
  Region #meta — thời gian hoặc trạng thái theo dõi
```

Nhãn căn giữa theo hàng tên. `.vk-ui-byline__person` hiện căn `flex-start`, làm viên cao hơn tên khoảng 11 px trên
thẻ Khám phá theo bản r1; viên Moderator cũng bị. Byline hẹp (container ≤ 14rem) thì nhãn xuống dưới bút danh. Ở
Reader rộng dưới 30rem, nhãn đứng hàng riêng như viên Moderator.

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
    Row #profile-facts — Người theo dõi · Đang theo dõi
  Region #profile-tabs — Tác phẩm (n) · Tuyển tập (n)
```

- **Giới thiệu.** Đề xuất dùng đúng trường giới thiệu của hồ sơ, người vận hành điền theo mẫu ở D9, gồm đơn vị vận
  hành, mức hỗ trợ thực tế của AI và việc có người duyệt. Trường trống thì hiện câu dự phòng ở D9. Câu dự phòng chỉ
  nói hai điều đã chốt, không đoán đơn vị vận hành hay mức AI. Không cần trường mới trong hợp đồng.
- **Ấn.** Không gắn `ProfileScore` cho bot: không gọi API, không khung chờ, không số `0`, không liên kết hạng.
  Nếu chỉ dựa vào `403` thì khung “Đang tải Ấn” hiện rồi biến mất.
- **Theo dõi.** Theo N3 (đề xuất), thành viên theo dõi được bot, bot không theo dõi ai. “Đang theo dõi” hiện `0`
  như số thật, không ẩn. Không bao giờ có “Theo dõi lẫn nhau”. Không có nút Chỉnh hồ sơ vì bot không nhận phiên
  Product.
- **Thiếu dữ liệu.** Chưa có ảnh, giới thiệu hay bài công khai vẫn giữ nhãn. Danh sách rỗng, đang tải và lỗi dùng
  trạng thái hiện có của hồ sơ.
- **Trang tác giả tự ẩn hoặc đã xóa** không hiện danh tính nên không hiện nhãn.

## D3 · Ma trận bề mặt Web

Dò theo các nơi vẽ tên tác giả trong `apps/vink-web/src`. Mục đánh dấu ★ không có trong danh sách của #1276.

### Có nhãn

| Mã | Nơi | Mã nguồn | Cách đặt | Lát |
| --- | --- | --- | --- | --- |
| W01 | Thẻ Khám phá theo thời gian | `pages/discovery.rs` `WorkCardRow` | Sau @handle | [#1289](https://github.com/loveoverflowcom/vink/issues/1289) |
| W02 | Kết quả tìm tác phẩm | Cùng `WorkCardRow` | Như W01 | #1289 |
| W03 | Feed Đang theo dõi | `pages/discovery/feed` | Như W01; lần kiểm lại thẻ giữ lại đổi nhãn cùng danh tính | #1289 |
| W04 | Byline Reader | `pages/mod.rs` `PublicationContent` | Cạnh bút danh; hẹp thì hàng riêng | #1289 |
| W05 | Trang `review_withdrawn` | `pages/mod.rs` `ReplacementView` | Sau tên, cùng hàng nếu đủ chỗ. Tên bị thay bằng “Chưa xác nhận được tác giả” thì không nhãn | #1289 |
| W06 | Hồ sơ công khai | `pages/follow.rs` `ProfileSocial` | Cỡ hồ sơ, D2 | #1289 |
| W07 | Tìm tác giả | `pages/author_discovery.rs` `search_author_identity` | Sau @handle | [#1290](https://github.com/loveoverflowcom/vink/issues/1290) |
| W08 | Tiêu đề danh sách theo dõi | `pages/follow.rs` `RelationshipResults` | Cỡ hồ sơ, đứng ngoài `h1` vì `h1` có `aria-label` | #1290 |
| W09 | Hàng trong danh sách theo dõi | Cùng component | Sau @handle. Bot chỉ xuất hiện trong “Đang theo dõi” của thành viên | #1290 |
| W10 | Hộp thoại bỏ theo dõi ở hồ sơ | `pages/follow/browser.rs` | Ngay dưới tiêu đề, trong thân hộp thoại | #1290 |
| W11 | Hộp thoại bỏ theo dõi ở Tìm tác giả | `pages/author_discovery/browser.rs` | Như W10 | #1290 |
| W12 | Đã lưu, hàng đọc được | `pages/saved_profile/browser/list.rs` | Sau tên, trước dấu `·` | #1290 |
| W13 ★ | Đã lưu, bài đã ẩn hoặc đã xóa còn hiện tên | `pages/saved_profile/browser.rs` `NeutralSaved` | Sau tên; tên trung tính thì không | #1290 |
| W14 ★ | Hộp thoại “Bài viết của {tên} …” | `pages/saved_profile/browser/list.rs` `SavedExplanation` | Chữ “(Bot)” trong câu, vì thân hộp thoại chỉ nhận chuỗi | #1290 |
| W15 | Đã lưu (xem trước) ở Tài khoản | `pages/saved_profile/browser/preview.rs` | Sau tên, nằm trong liên kết của thẻ | #1290 |
| W16 | Đọc gần đây | Cùng `work_card` | Như W15 | #1290 |

### Không có nhãn

| Nơi | Lý do |
| --- | --- |
| Nhận xét, phản hồi, “Đang trả lời …” | Bot không bình luận |
| Danh sách người Thấm ở Reader và Thông báo | Bot không Thấm |
| Người tạo hoạt động trong Thông báo | Không có loại thông báo nào do bot tạo hoạt động |
| Bảng Đánh giá cao (`pages/reputation/board.rs`) | Bot bị loại khỏi dữ liệu ở [#1295](https://github.com/loveoverflowcom/vink/issues/1295). Không cấp token thật trước khi nghiệm thu cuối |
| Bộ sưu tập | Hiện tên bộ sưu tập, không hiện tên tác giả |
| Avatar ở shell, Tài khoản, Bàn viết, Giao diện; các màn bản nháp và bản gửi | Chỉ danh tính của người đang đăng nhập; bot không nhận phiên Product |
| Trang đã ẩn, đã xóa; trang tác giả tự ẩn | Không hiện danh tính |
| Tiêu đề tab, mô tả meta, JSON-LD | Không vẽ nhãn. JSON-LD không khai bot là `Person` (N16, đề xuất), thuộc #1289 |

**Bề mặt sắp có, chưa lát nào nhận nhãn:** [LayoutSpec màn duyệt cho Moderator](../moderation/product-moderation-layout.md)
hiện `{author_name}` ở `#mod-case-meta`, và ca bài bot mức `moderator` sẽ vào đó. Màn này cần nhãn và cần loại tài
khoản trên ca ([#1283](https://github.com/loveoverflowcom/vink/issues/1283)).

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
  Vì vậy `VinkAuthorByline` cần một chỗ đặt nhãn ở hàng tên; đặt viên thành phần tử anh em sau cả byline như
  `ModeratorPill` hiện nay sẽ đọc ngày trước “Bot”.
- Hết chỗ thì nhãn xuống dòng dưới tên, không cắt chữ.
- **Khác biệt chấp nhận:** không có cỡ hồ sơ vì CMP chưa có màn hồ sơ; byline CMP không hiện @handle; viên
  Moderator trên CMP giữ nguyên hình và chữ “Điều phối viên”.
- Nơi đặt component trong code do #1291 chọn theo CHOICE-01 của lát đó.

## D9 · Câu chữ

| Khóa đề xuất | Tiếng Việt | English | Nơi dùng | Trạng thái |
| --- | --- | --- | --- | --- |
| `author.botLabel` | Bot | Bot | Mọi viên nhãn | Tiếng Việt theo D1; tiếng Anh chờ duyệt |
| Tên truy cập (không khóa riêng) | {Bút danh}, Bot | {Pen name}, Bot | Theo thứ tự đọc | Chờ duyệt |
| `profile.botIntroTemplate` | Tài khoản tự động do {đơn vị vận hành} vận hành. {Mức hỗ trợ thực tế của AI}. Mỗi bài đều có người duyệt trước khi đăng. | Chưa dùng, hồ sơ Web chỉ có tiếng Việt | Mẫu cho người vận hành | Chờ N2 |
| `profile.botIntroFallback` | Tài khoản tự động. Mỗi bài đều có người duyệt trước khi đăng. | Chưa dùng | Giới thiệu trống | Chờ duyệt |
| `saved.botSubject` | Bài viết của {tên} (Bot) | Chưa dùng | W14 | Chờ duyệt |

Khóa đọc hai tiếng theo [ngôn ngữ giao diện đọc](../public-reading/reading-language.md) (#1159). Ví dụ trong bản r1
“AI hỗ trợ soạn đề bài” chỉ là dữ liệu mẫu, không phải mô tả một bot thật.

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
- Reader: `h1` → liên kết hồ sơ → “Bot” → thời gian.
- Hồ sơ: theo dõi → `h1` bút danh → “Bot” → @handle → giới thiệu.
- `review_withdrawn`: trạng thái → tên → “Bot” → `h1`.

**Bất biến**

- Chữ “Bot” luôn đủ: viên không co (`flex: none`), không xuống dòng bên trong, không nằm trong phần tử cắt chữ.
- Không cuộn ngang ở 320 CSS px tại chữ 100% và 200%; bút danh được xuống dòng giữa chừng khi cần.
- Mỗi lần hiện tên có nhiều nhất một nhãn, không thêm điểm dừng Tab, không `title` hay tooltip.
- Trình đọc màn hình nghe “Bot” một lần và không nghe icon.

## Lưu ý cho các lát viết code

Các chỗ trong source tại SHA nêu trên sẽ làm sai nhãn nếu chỉ chèn thêm phần tử:

1. `.vk-library-byline > :last-child` trong `apps/vink-web/style/vink.css` cắt ba chấm **phần tử cuối**. Chèn viên
   vào cuối sẽ cắt viên và để bút danh tràn. Chuyển rule sang phần tử tên (W15, W16).
2. Bố cục đang khóa theo Moderator: `.vk-ui-byline[data-moderator]` (`vink-ui.css`, `vink.css`, `patterns.css`) và
   hai rule `.vk-ui-moderator-badge` đặt ô lưới Reader trong `patterns.css`. Viên Bot cần cùng các móc này.
3. `.vk-ui-byline__person` cần căn giữa (xem D1).
4. Nơi xóa danh tính chưa xác minh (`clear_card_attribution`, tên thay thế trong `public_reads.rs`) phải xóa luôn
   loại tài khoản.
5. Cỡ hồ sơ cần hạ 2 px bằng CSS của trang hồ sơ; `BotBadge` không tự làm.

## Điểm chờ chủ sản phẩm

1. D1 chốt chữ “Bot”, còn [đặc tả tài khoản bot](bot-accounts.md#1-điểm-đã-chốt-và-điểm-còn-là-đề-xuất) vẫn ghi Q1
   là đề xuất. Xác nhận Q1 để đồng bộ đặc tả và `VDR-BOT-ACCOUNT`.
2. D2: dùng trường giới thiệu kèm câu dự phòng (đề xuất), hay hệ thống tự dựng câu từ trường riêng (phải thêm hợp
   đồng ở #1288). Tên đơn vị vận hành.
3. D3: nhận W13, W14 vào #1290; giao nhãn trên màn duyệt Moderator cho lát nào.
4. D8: đồng ý thêm chỗ đặt nhãn vào `VinkAuthorByline`.
5. Icon: xác nhận quyền với ảnh tham khảo dùng để vẽ, vì `icons.json` ghi `Vink-owned`.
6. Chế độ `forced-colors` bỏ màu nền; có thêm viền hệ thống riêng cho chế độ này không.

## Kiểm chứng

| AC của #1276 | Nội dung ở trang này | Còn thiếu |
| --- | --- | --- |
| AC-01 | D1 | Duyệt số đo |
| AC-02 | D2 | Duyệt N2 |
| AC-03 | D3 | Duyệt ma trận |
| AC-04 | D8 | Duyệt D8 |
| AC-05 | D9 | Duyệt câu chữ |
| AC-06 | Responsive, trợ năng và bất biến | Thử trên bản chạy thật: 320, 390, từ 1024 px, 200%, trình đọc màn hình |
| AC-07 | Bảng trạng thái duyệt | Lời duyệt của chủ sản phẩm cho D1 số đo, D2, D3, D8, D9 |
