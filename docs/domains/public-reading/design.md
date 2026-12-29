# Khám phá và trình đọc công khai — #9, lớp đọc v3

**Thị giác hiện hành:** [LayoutSpec R4.3](../../design-system/application-layout.md).
Các mục r1/r2 bên dưới giữ lịch sử và hợp đồng đọc/search/return còn hiệu lực.
Trên Product Web, [mục D của LayoutSpec](../writing/writing-outline-layout.md#d-mục-lục-khi-đọc-r1r3)
giữ cỡ chữ và cách điều hướng đã duyệt ở [r5 ngày 28/12/2026](https://github.com/loveoverflowcom/vink/issues/1425#issuecomment-8153742709).
[#1440 ngày 29/12](https://github.com/loveoverflowcom/vink/pull/1440) chuyển cột và ngăn mục lục sang phải.
Khi có thông báo về phiên bản, cột bắt đầu ngang tiêu đề bên dưới thông báo.
Trình đọc lấy nhãn và neo `muc-N` từ chính cây Markdown của bản đang hiển thị. Trang công khai
chỉ đọc projection công khai, giữ cách đặt tên của bản lịch sử. Trang Xem nháp dùng bản riêng
đã lưu và quy tắc H1 mở đầu của r4. Khi có ít nhất hai đề mục ngoài tên, cột phải hoặc ngăn
trượt bên phải cho phép chuyển mục. Lần nhảy đầu ghi một bước lịch sử, các lần tiếp theo thay neo tại chỗ.
Mọi trang đọc Markdown dùng cỡ H2, H3, H4 lần lượt 1.5rem, 1.25rem, 1.0625rem.

**Ngày:** 01/11/2026 · **Nền:** `develop@c6a8a29` · **Phạm vi:** ED-01/UX-01 một phần;
giữ WR-03, INV-02/INV-08. Không nghiệm thu toàn bộ các yêu cầu hoặc S-01–S-05.

## Nguồn và quyết định triển khai

- [Issue #9](https://github.com/loveoverflowcom/vink/issues/9), gồm
  [cập nhật v3](https://github.com/loveoverflowcom/vink/issues/9#issuecomment-6556317033).
- [Issue #14](https://github.com/loveoverflowcom/vink/issues/14) phân chia A: đọc công khai,
  B: owner/contracts/quyền, C: tương tác thật. Thay đổi này chỉ thuộc A.
- [LayoutSpec v3](https://drive.google.com/file/d/1F2tieZPb2-PsR7Tn3vD0xvIlEwBQf2Ne/view),
  [ảnh sáng](https://drive.google.com/file/d/1zisVyoflOQo-d4sAa9g5gIkTXzCuwgUR/view),
  [reader](https://drive.google.com/file/d/1YpplBQpYfkZGlV_NTe6Mc83AJIectNqT/view).
  Đây là thiết kế có dữ liệu mẫu; không phải bằng chứng Vink runtime.

**HOW:** `/` → `Home`/`WorkCardView` → `/w/{id}/{slug}` → `Reader`/`PublicationView`
→ `DocumentView`. SSR dùng `PublicReads` trong tiến trình qua adapter ở
[ssr.rs](../../../services/vink-app/src/http/ssr.rs); browser dùng API v1 với DTO của consumer.
`Vink::public_works` giới hạn 12; `PgStore` chỉ join `publications` → revision được trỏ tới,
không join `working_drafts`. Thiếu publication trả 404; lỗi storage trả 503, không đổi thành rỗng.

**WHY có nguồn:** vision yêu cầu hữu ích khi ít nội dung. Cập nhật #9/#14 chọn luồng nhiều bài,
không tiếp tục spotlight đơn lẻ. Decision log tách nháp riêng với snapshot đang công khai.
**Lựa chọn triển khai:** giữ nguyên query/contract và thứ tự ngày đăng, trình bày thành luồng
hữu hạn, có điểm dừng và lời mời viết. Không tải manuscript riêng để bổ sung excerpt cho card.
Không đổi authority, state transition hay publication semantics; không cần thêm behavior model.

**Khoảng trống:** `WorkCard` chỉ có ID/title/byline/date; chưa có owner cho tiêu điểm biên tập,
excerpt, genre, intent, câu hỏi, counts, bookmark hay feedback. Các vùng tương ứng của v3 chưa
thể nối dữ liệu thật. B/C của #14 cần quyết định identity/discussion và hợp đồng do service sở hữu.

## LayoutSpec r1 — đã nêu trước lần sửa UI

Khách tìm bài để đọc; hành động chính là link “Đọc tác phẩm” có tiêu đề bài. Hành động phụ
là “Bắt đầu viết” tới Bàn viết, không tạo nháp hoặc xuất bản ngay.

```text
Screen #explore — /
  Region #explore-heading — Khám phá + lời dẫn v3
  Grid .vk-discover-grid
    Region #community-stream — tác phẩm công khai, theo ngày đăng
      Region #public-scope — tối đa 12 tác phẩm
      List .vk-public-list — tên tác giả, ngày UTC, title và link reader thật
      Region #feed-end — hết danh sách đã tải
    Aside #context
      Region #writing-prompt — “Một nơi bạn nhớ” + Bắt đầu viết
      Note .vk-reading-note — lời nhắc đọc kỹ
Screen #reader — /w/{id}/{slug}, thuộc Khám phá
  Link #reader-return — về /
  Article #reader-paper — data-revision từ publication
    Header #reader-header — title → byline/ngày ([nhịp hiện hành](#đầu-bài-tiêu-đề--tác-giả--nội-dung))
    Body .vk-document — đoạn/khổ/dòng/thụt lề, text được escape
```

Desktop ≥1200px chia luồng/context khoảng 2.4:1; dưới đó context xuống sau danh sách,
không biến mất. Giữ breakpoint rail của #7: mở mặc định từ 1100px, gọn ở tablet/editor,
manual preference ghi đè. Đây là delta có chủ ý với mốc 1200px cho rail của prototype v3.
Màn 320/390px giữ một cột, lề của shell; tiêu đề và từ dài wrap, không ellipsis. Reader giới hạn
`--vk-measure` 42rem, không có card cho từng đoạn. Cuộn trang chính, không sticky/overlay mới;
bottom bar và safe-area do shell hiện có sở hữu. Focus theo DOM, ring `--vk-focus`, link ≥44px.

Sáng/tối cùng cấu trúc, dùng token sẵn có: surface-container-low cho danh sách,
tertiary-container/on-tertiary-container cho lời mời viết, primary cho link. Font tự host
Be Vietnam Pro/Literata. Không đổi logo, font asset hay appearance owner.

Loading có `role=status`; rỗng có lời giải thích và đường viết; unavailable có `role=alert`,
link tải lại thật và lối về Khám phá. Reader missing/unpublished là 404; dependency failure là
503. Không có dữ liệu cũ dưới trạng thái lỗi. Link đọc và nội dung metadata có sẵn trong HTML
server, khách không gặp login wall.

**Delta capability r1 so với mockup:** không spotlight khi chưa có cấu hình có nguồn; chưa có search,
intent filter, excerpt, genre, câu hỏi, số phản hồi, nút lưu/góp ý hay nhãn tuyển chọn/cá nhân hóa.
Ở r1 không có trạng thái bộ lọc để khôi phục; reader-return dùng `/`. Phần search/return được
mở rộng ở r2 bên dưới; các khoảng trống metadata và tương tác vẫn giữ nguyên.
Gợi ý viết là copy tĩnh do trang sở hữu, không tự nhận là một thử thách cộng đồng đang mở.

LayoutSpec r2 (tìm trong danh sách đã tải) đã thay bằng tìm kiếm toàn thư viện. Bằng chứng r1/r2:
[bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/public-reading/design.md#bằng-chứng-local-và-review--01112026).

## LayoutSpec R5 — phân tầng tác phẩm, thẻ và Nhận xét (#711)

Chủ sản phẩm duyệt hướng ngày 30/11/2026 (khái niệm, không duyệt pixel); `References:
NO_APPROVED_REFERENCE`. Nguyên tắc: **không viền, nhưng có ranh giới** — nhóm bằng fill, khoảng
cách và một đường phân cách theo [design system](../../design-system/README.md).

```text
Screen #reader — /w/{id}/{slug}
  Link #reader-return · Region #reader-freshness
  Article #reader-paper — canvas phẳng, giữ measure 42rem
    Header #reader-header — title → byline (không còn thẻ chen giữa)
    Body .vk-document
    Footer .vk-reader-footer — đường phân cách outline-variant, kết thúc tác phẩm
      List .vk-reader-tags — pill bg-content, link /tags/{tagId}/{slug}; không thẻ → không render
      #work-endorsement — Thấm/Lưu và ghi chú hiện hữu
  Collections (khi có ngữ cảnh/bộ liên quan)
  Section #feedback-region — bề mặt bg-content bo xl (thẻ rời R4.2), dùng chung cho
    toàn bộ Nhận xét và nhận xét được liên kết; nội dung/thứ tự bên trong giữ nguyên
```

Lựa chọn: CHOICE-01 chọn canvas phẳng + footer có phân cách + Nhận xét là bề mặt riêng; bỏ
phương án bọc cả bài trong một card vì làm co measure và thêm inset cho thơ ở 320/390px.
CHOICE-02 đưa thẻ xuống footer để đầu bài dẫn thẳng vào văn bản; đánh đổi là bài dài phải cuộn
mới thấy thẻ. CHOICE-03 compose tại Reader và một hằng lớp chung cho hai biến thể `#feedback-region`,
không thêm component hay token. Tinh chỉnh thêm: bài không có thẻ trước đây vẫn để lại `<ul>` rỗng
kèm khoảng trống trên desktop; nay không render. Forced colors thêm viền hệ thống cho pill thẻ và
bề mặt Nhận xét.

## Đầu bài: tiêu đề → tác giả → nội dung

Chủ sản phẩm duyệt ngày 17/12/2026 trên bản vẽ ở 390 và 1440 CSS px, sáng/tối. Tiêu đề là điểm nhấn
duy nhất của đầu bài; tác giả và ngày là thông tin phụ, rồi đến thân bài. Áp dụng cho Web; CMP giữ
thứ tự tương ứng ở [màn mobile](#layoutspec-mobile-reader--màn-đọc-công-khai-cmp-1061).

```text
#reader-return
#reader-header
  H1 — title chụp cùng bản công khai
  WorkByline — [avatar 44] Tên 500
                          @handle · ngày
Body .vk-document
```

- **Không có nhãn “Bản công khai”.** URL này chỉ trả bản công khai. Trang thay thế tự nêu trạng
  thái; Bàn viết giữ nhãn vì tác giả có nhiều bản.
- **H1 Markdown.** H1 là khối mở đầu được đưa lên trên byline và giữ anchor `muc-N`. H1 sau lời đề,
  trong trích dẫn hoặc trong văn bản nguyên dạng giữ vị trí nguồn; khi đó đầu bài chỉ có byline.
  Bản Markdown, title và thứ tự anchor không đổi.
- **Khoảng cách.** Từ 760 CSS px: tiêu đề → byline 24 px, byline → nội dung 32 px, H1 dùng vai trò
  `display`. Hẹp hơn: 16 px, 24 px và `headline`.
- **Ngày.** Nằm ngoài link hồ sơ, cùng hàng với `@handle`; thiếu handle thì ngày đứng đầu hàng.
  Huy hiệu Điều phối viên cạnh tên; byline hẹp hơn 30 rem thì xuống hàng riêng bên dưới.
  Nút ngày cao bằng dòng chữ, vùng nhấn kéo xuống dưới cho đủ 44 px. Khi byline rộng tối đa 14 rem,
  avatar, tên và ngày xếp dọc theo [#192](../discovery/tag-discovery-design.md#192--nhịp-đọc-và-byline-ở-chữ-lớn).

## LayoutSpec Mobile Reader — màn Đọc công khai CMP (#1061)

Kế thừa [LayoutSpec R5](#layoutspec-r5--phân-tầng-tác-phẩm-thẻ-và-nhận-xét-711) và `UX-01` cho
`ReaderScreen` trong `apps/vink-mobile/shared` (`vink.mobile.shared.ui.reader`). Nguyên tắc: đọc
văn xuôi và thơ trên nền phẳng `ColorRole.BgPage` không bọc khung quanh thân bài; giữ nguyên
dòng, thụt đầu dòng, khổ thơ và dạng Unicode gốc của nguồn; tách biệt tuyệt đối trạng thái thay
thế và không giữ nội dung cũ khi quyền hiển thị bị rút.

```text
Screen #mobile-reader — canvas ColorRole.BgPage, max measure VinkDimens.Measure (672.dp), lề ngang 16.dp (< 600.dp) / 24.dp (>= 600.dp)
  TopBar (tối thiểu 56.dp) — Back tùy chọn ở đầu · Refresh (VinkIconButton 48.dp, Disabled và stateDescription khi inFlight != null) ở cuối khi đã có content
  VinkContentRegion — lớp EdgeProgress 4.dp phủ mép trên khi làm mới (0.dp xê dịch thân bài)
    [Initial Load: Absent + Loading]
      Skeleton #reader-skeleton — rememberLoadingGate + VinkSkeleton(Card), nhãn "Đang mở tác phẩm…", thông báo chậm lịch sự sau 8s
    [Initial / Revoked Failure: Absent + Failed | Cancelled]
      StatePanel #reader-failure — NotFound (404, không Retry) | Unavailable (503, có Retry; giữ panel + PendingRecovery khi thử lại, chuyển focus sang resultFocus nếu focus còn ở panel) | Unreadable (không Retry) | Cancelled (trung tính)
    [Replacement: Hidden | AuthorDeleted | ReviewWithdrawn]
      ReplacementView — căn giữa trên nền trang, liveRegion = Polite; tháo hoàn toàn Article khỏi cây UI và semantics
        Icon VisibilityOff → Tên tác giả (chỉ ReviewWithdrawn) → H1 (nhãn trạng thái) → "Khám phá" mở trang chủ Web (khi host cho mở liên kết)
    [Published: Present]
      ScrollContainer (ScrollState trong RAM theo state.work và state.generation, giữ vị trí khi làm mới cùng bài)
        Article #reader-paper (SelectionContainer cho văn bản thân bài)
          Header #reader-header — H1 có điều kiện → VinkAuthorByline(Reader, narrow, ngày UTC, huy hiệu Điều phối viên nếu isModerator == true)
          Body — khối đọc Default (khổ/dòng/thụt lề) hoặc AST CommonMark lõi an toàn
          Footer #reader-footer (chỉ render khi có tags hoặc childTags) — VinkDivider + FlowRow pill BgContent / OnSurfaceVariant
      FreshnessSlot (ghim phía dưới vùng cuộn để đọc được khi đang ở giữa bài)
        Update (state.update != null) — nút "Có bản mới", tên "Xem bản mới của tác phẩm" (chuyển revision, cuộn về 0 và focus tiêu đề)
        RefreshFailureNotice (người đọc vừa bấm Làm mới, Unavailable && inFlight == null) — VinkInlineNotice(Warning): "Chưa làm mới được" + "Thử lại"; hiện được cùng lúc với Update
```

### Ảnh giữa các đoạn (#1224)

`DESIGN_PROPOSED`, theo [LayoutSpec R2 của Reader](../writing/editor-images-layout.md#khi-đọc-và-duyệt). Chưa có mốc hình được duyệt riêng cho native.

```text
Body
  Paragraph — phần chữ trước ảnh
  Picture #reader-picture-N — khối riêng trong cột chữ, căn giữa
    [Chờ | Đã có] Khung đúng tỷ lệ, nền PictureMatte, bo RadiusMd · vai trò ảnh, tên là mô tả của tác giả hoặc "Ảnh"
    [Lỗi] Nền SurfaceContainerLow, rộng bằng cột — mô tả → "Chưa tải được ảnh này." (Polite) → "Thử lại" (tên "Thử lại ảnh N")
    [Mất quyền | có bản mới chờ xem] không còn khung, mô tả hay khoảng trống
  Paragraph — phần chữ sau ảnh
```

- **Cỡ khung:** rộng tối đa bằng cột, cao tối đa `clamp(320dp, 65% chiều cao màn Đọc, 720dp)`. Ảnh nhỏ giữ cỡ gốc. Ảnh rộng từ 90% cột thì chạm hai lề.
- **Giữ chỗ:** khung có đúng cỡ trước khi tải. Khi lỗi, khung không thấp hơn lúc chờ, chỉ cao thêm khi chữ lớn cần chỗ. Khi mất quyền, vùng cuộn bù
  phần ảnh đã khuất phía trên để dòng đang đọc đứng yên.
- **Trong thơ:** ngắt dòng và khoảng trắng sát ảnh không thành dòng trống. Ảnh trong trích dẫn hoặc danh sách theo bề rộng của chỗ đó.
- **Liên kết:** liên kết bọc quanh ảnh thành chữ thường, để **Thử lại** không nằm trong một liên kết. Chọn chữ bỏ qua khung ảnh.
- **Tiếng Anh:** "Couldn’t load this image." và "Retry image N", chờ duyệt câu chữ. Chỉ CMP có hai câu này, Web giữ tiếng Việt.

### Quy tắc đặt H1 đầu theo định dạng (`VDR-DOCUMENT-SOURCE-FORMAT@r2`)

- **`LegacyLiteral` (`default`) hoặc `Markdown` không có H1:** `Header` hiển thị
  `H1(displayTitle)` → `Byline`; `Body` hiển thị toàn bộ thân bài.
- **`Markdown` có H1 đầu làm khối mở đầu (`leadingH1 == true`):** `Header` hiển thị
  `H1(displayTitle)` → `Byline`, còn `Body` bỏ khối H1 đầu tiên đó để thứ tự đọc luôn
  là `tiêu đề → tác giả → thân bài` và không lặp tiêu đề. Liên kết `#muc-1` cuộn về đầu bài.
- **`Markdown` có lời dẫn trước H1 đầu (`hasH1 && !leadingH1`, kể cả fallback độ sâu > 24 có H1):**
  `Header` chỉ giữ `Byline`, còn `H1(displayTitle)` giữ đúng vị trí trong `Body`
  (không lặp ở đầu trang).

### Responsive, Sáng/Tối, chữ 200%, giảm chuyển động và focus

- **Màn hẹp (`< 600.dp`) và màn rộng (`>= 600.dp`):** H1 dùng `TypeRole.Headline` trên màn hẹp và
  `TypeRole.Display` từ `600.dp` trở lên; tất cả nút hành động, notice và pill thẻ dùng `FlowRow`
  để xuống dòng tự nhiên; khối mã nguồn dùng `horizontalScroll` để không tràn ngang ở `360.dp`.
- **Sáng/Tối & cỡ chữ 200%:** toàn bộ màu lấy từ `LocalVink.current.colors` (`BgPage`,
  `OnSurface`, `OnSurfaceVariant`, `BgContent`, `OutlineVariant`, `SurfaceContainerLow`), kiểu
  chữ lấy từ `VinkTextRoles` (`sp` nhân một lần với `fontScale`), bảo đảm đủ chỗ cho dấu tiếng Việt
  ở `fontScale = 2.0`.
- **Giảm chuyển động & focus:** khi `LocalVink.current.motion.loopsRun == false`, `VinkEdgeProgress`
  và `VinkSkeleton` dừng vòng lặp (`loopRunning == false`) nhưng vẫn giữ nguyên nhãn và trạng thái.
  Mở lần đầu giữ focus của host. Làm mới cùng bài giữ vị trí cuộn cả khi đang tải, gặp 503 hoặc
  có bản chờ. Chọn “Có bản mới”, đổi bài hoặc chuyển giữa bài và trang thay thế đưa vị trí cuộn
  về `0` và focus vào tiêu đề mới. Mất nội dung do 404 cũng kết thúc vị trí đọc cũ, kể cả khi
  host mở lại cùng bản trước khung hình tiếp theo. Chỉ thanh trên có nút “Quay lại” khi host
  cung cấp `onBack`. Bảng lỗi cuộn riêng dưới thanh trên để đọc hết thông báo ở chữ 200%
  và chỉ có nút “Thử lại” khi lỗi tạm thời.
