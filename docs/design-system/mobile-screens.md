# Màn mobile CMP · Khám phá, Đọc, Bàn viết, Viết, Tài khoản

LayoutSpec r3, 26/12/2026, thêm lối vào pháp lý 28/12/2026 · liên quan [#1104](https://github.com/loveoverflowcom/vink/issues/1104),
[#1117](https://github.com/loveoverflowcom/vink/issues/1117) ·
[canvas Vink Mobile](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws) (riêng tư, chủ sản phẩm mở được) ·
[ảnh và bản bấm thử trên Drive](https://drive.google.com/drive/folders/1LaDci6-XaPD411aF-PjSuPuBU6RsP3Xh)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Ngày 26/12/2026 chủ sản phẩm chọn hướng A cho Khám phá, chữ đặt thẳng trên nền trang, và yêu cầu bỏ hoặc rút chữ thừa, chuyển phần chỉ trình đọc màn hình cần sang cây ngữ nghĩa. Cùng ngày chốt thêm: nút lệnh có icon đứng trước nhãn; một mặt viết không có ô tiêu đề riêng, theo Web; cỡ chữ theo hệ thống; ô tìm bỏ viền; không có công tắc Công khai khi gửi duyệt; nút nổi “Viết” thay câu gợi mở; lọc thẻ nằm trong màn Tìm. Hàng phẳng của Khám phá và Bàn viết đã được duyệt theo `VDR-DESK-TABS@r2`. Ngày 28/12/2026 duyệt [lối vào Điều khoản và Chính sách](../domains/accounts/legal-pages-design.md#lối-vào-gọn). Phần còn lại là `DESIGN_PROPOSED`. |
| Mốc thị giác | `NO_APPROVED_REFERENCE`. Chọn hướng chưa phải duyệt ảnh chuẩn. |
| Triển khai | [#1377](https://github.com/loveoverflowcom/vink/pull/1377) đã thêm mẫu Preview cho bốn màn Đọc, Bàn viết, Viết, Tài khoản ([#1348](https://github.com/loveoverflowcom/vink/issues/1348)); mẫu Khám phá và màn Tìm có hàng phẳng, thẻ lọc và kết quả theo nhóm ([#1347](https://github.com/loveoverflowcom/vink/issues/1347)). Mẫu Tài khoản có lối vào pháp lý trong Cài đặt và Đăng nhập ([#1406](https://github.com/loveoverflowcom/vink/issues/1406)). App mobile chưa có đăng nhập, Bàn viết và gửi nhận xét, nên bốn màn sau mô tả giao diện đích. |
| Kiểm chứng | Bản bấm thử HTML chạy qua trong Chromium ở 390 px. Xem [kiểm chứng lối vào pháp lý](../domains/accounts/legal-pages-design.md#kiểm-chứng) trên CMP Desktop. Bốn màn Đọc, Bàn viết, Viết, Tài khoản qua [ma trận](../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview/MobileMatrixTest.kt) 320/390/834 dp × chữ 100/200% × sáng/tối trên JVM, và đã xem cùng ma trận trên máy ảo Android 17. Máy thật: Galaxy Tab SM-X133 (Android 16) chạy bốn màn ở 100/200%. Bộ gõ thật ghi tại [bảng bàn phím](vietnamese-ime.md#ac-01--ma-trận-thiết-bị-bàn-phím-chế-độ-gõ). iPhone, iPad thật, TalkBack và VoiceOver là **NOT_RUN**. |

Quyền, nghĩa trạng thái và quy tắc lưu thuộc [các miền](../domains/README.md). Trang này chỉ sở hữu bố cục và chữ
trên mobile. Bài, tác giả và số liệu trên canvas đều là mẫu.

## Quy tắc chữ trên màn

| Xử lý | Khi nào | Ví dụ |
| --- | --- | --- |
| Bỏ | Lặp lại tiêu đề, nhãn nút hoặc điều đang thấy; trấn an chung chung; lời mời chen vào nội dung | “Thử một từ khóa khác.” dưới “Không tìm thấy kết quả” |
| Chuyển sang ngữ nghĩa | Người nhìn hiểu từ vị trí hoặc biểu tượng, người nghe thì không | Mũi tên và tên trên màn; nhãn đọc “Đang trả lời Lê Mai” |
| Giữ trên màn | Lỗi, lý do bị chặn, việc phải làm, hậu quả không hoàn tác được, trạng thái duyệt | “Cần tiêu đề để gửi”, “Không thể hoàn tác” |

- Mỗi trạng thái có tối đa một câu và một hành động chính. Chỉ thêm câu thứ hai khi nó nêu hậu quả.
- Nút dùng động từ của đúng việc: “Đăng nhập để viết”, “Thử lại”. Không có câu giải thích đứng cạnh.
- Chữ chuyển sang ngữ nghĩa phải nằm ở đúng phần tử nó mô tả (`contentDescription`, `stateDescription`, `heading()`
  hoặc `liveRegion`), không gom vào một nút ẩn. Thay đổi trạng thái đọc `Polite`, không lặp khi dựng lại màn.
- Không chuyển điều người nhìn cũng cần biết sang ngữ nghĩa.

## Nền chung

Khung 390 × 844, lề 16, vùng chạm tối thiểu 48 dp, màu và chữ theo
[tokens.json](../../packages/ui-system/shared/tokens.json). Nền trang, thanh trên và thanh dưới cùng `bg-page`.
Thanh dưới theo [navigation contract](../../packages/ui-system/shared/navigation.md): Khám phá → Bàn viết → Tài khoản. Từ 600 dp
đổi thành rail. Màn con (Tìm, Đọc, Viết) không có thanh dưới. Chữ 200% xuống dòng, số liệu
rơi xuống dưới tên tác giả, không cắt nhan đề.

Ô nhập một dòng, gồm ô tìm, không có khung và nền: chỉ có gạch chân 1 dp tương phản từ 3:1 với nền, khi đang nhập
đổi thành 2 dp màu primary.

Nhan đề là liên kết duy nhất tới bài, vùng chạm phủ cả hàng. Nút Sửa và Bỏ lưu nằm trên lớp đó và có tên riêng
kèm nhan đề.

### Nút

- Nút lệnh có icon 20 dp đứng trước nhãn: Thử lại, Lưu, Gửi duyệt, Đăng nhập, Theo dõi, Xóa. Icon là trang trí, tên đọc
  lấy từ nhãn.
- Chỉ có chữ: Hủy, Tất cả, Quên mật khẩu, và thẻ lọc chưa chọn.
- Hàng nút của trình viết không đủ chỗ thì Gửi duyệt và Lưu thu về icon, giữ nguyên tên đọc. Không để nút rơi xuống
  hàng khác.
- Lưu dùng cùng hình đĩa mềm với [nút Lưu của Web](../../apps/vink-web/src/pages/desk.rs), Cài đặt dùng bánh răng Material.
  Dùng `save` và `settings` trong [icons.json](../../packages/ui-system/shared/icons.json).

### Cỡ chữ

App theo cỡ chữ của hệ thống và không có mục Cỡ chữ trong Cài đặt. [Giao diện R1](appearance-preferences.md) lưu cỡ chữ trên
từng thiết bị Web nên không có giá trị nào cần đồng bộ. Phông chữ vẫn là Be Vietnam Pro và Literata.

- Mọi cỡ chữ dùng `sp`. Không đặt trần cho `fontScale`, không ghi đè `LocalDensity`.
- Android 14 trở lên cho tới 200%. Compose Multiplatform 1.13 trên iOS đọc Dynamic Type và quy thành 0,8 đến 1,8.
- Kiểm mỗi màn ở 0,8, 1,0 và 2,0, gồm lúc đổi cỡ chữ khi app đang mở và còn chữ chưa lưu.

## Khám phá và Tìm

```text
Screen #discover
  Row #top — logo, Khám phá (H1), Tìm kiếm
  Row #active-tag — thẻ đang lọc, bấm để bỏ; vắng khi không lọc
  List #works — hàng bài dùng chung với Web
Screen #search
  Form #query — Quay lại, ô tìm gạch chân, Xóa chữ khi có chữ; gửi bằng phím Tìm của bàn phím
  Region #browse — khi ô trống: Dạng bài, Chủ đề
  Row #scope — khi có từ khóa: Tất cả, Tác phẩm, Tác giả
  List #results — H2 theo nhóm, đánh dấu chữ khớp
```

Hàng bài, số đo và trạng thái của hàng theo [LayoutSpec hàng bài](../domains/discovery/work-list-design.md), chung cho Web và CMP. Tablet
có rail 96 và một cột chữ rộng tối đa 672.

Mở màn Tìm thì con trỏ vào ô và bàn phím hiện ngay. Kính lúp không lặp lại trong ô. Thẻ lọc nằm trong màn này, không
có hộp bộ lọc riêng. Ít bài thì chỉ hiện các bài đang có. Hết danh
sách thì dừng, không ghi “Đã hết danh sách”.

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Đang tải | Khung chờ theo hình của hàng | “Đang tải tác phẩm” |
| Không tải được | “Chưa tải được tác phẩm”, Thử lại | |
| Không có kết quả | Tranh, “Không tìm thấy kết quả” | Tranh là trang trí |

## Đọc và nhận xét

```text
Screen #reader
  Row #top — Quay lại, Làm mới
  Article — nhan đề (H1), tác giả và ngày, nội dung giữ đoạn và khổ thơ
  Row #tags — dạng bài, chủ đề
  Group #response — Thấm và số người, Lưu
  Region #comments — Nhận xét (H2), ô viết, hai tầng trả lời
```

Hàng Thấm và Lưu nằm cuối bài, không ghim trên màn đọc.

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Có bản mới | Nút nổi “Có bản mới” | “Xem bản mới của tác phẩm” |
| Làm mới không được | Giữ bài đang đọc; “Chưa làm mới được”, Thử lại. Chỉ hiện khi người đọc tự bấm Làm mới; đứng yên tới khi xử lý | `Polite` |
| Bài đã ẩn | “Nội dung đã được ẩn”, Khám phá | |
| Khách bấm Thấm, Lưu, nhận xét | Bảng đăng nhập có tiêu đề theo việc: “Đăng nhập để lưu bài”. Đăng nhập xong ở lại bài, không tự làm thay việc vừa bấm | |
| Đang viết nhận xét | Ô viết, Hủy, Gửi | “Nhận xét hiện công khai sau khi được duyệt.” |
| Nhận xét đã gửi | “Chờ duyệt” cạnh tên | |
| Trả lời ở tầng hai | Mũi tên và tên | “Đang trả lời” kèm tên |

## Bàn viết

```text
Screen #desk
  Row #top — Bàn viết (H1), Tìm (chỉ ở Đã đăng)
  Row #tabs — Đã đăng, Bản nháp kèm số; Lọc và sắp xếp chỉ ở Đã đăng
  List #works — hàng phẳng trên bg-page, cách nhau bằng nét mảnh
    Item — dạng bài · ngày đăng hoặc tạo · lần sửa / nhan đề / trích đoạn
    Row #review — trạng thái duyệt, cả dải mở chi tiết
    Row foot — Sửa ở trái, số liệu khi đã đăng ở phải
  Fab #write — Viết
```

“Bản nháp” luôn hiển thị bài mới cập nhật trước, kể cả khi “Đã đăng” đang xếp theo tên.
Không lặp nhãn “Chưa có bản công khai” trên hàng nháp. Giữ dải báo kiểm duyệt khi có.
Dòng ngày ghi như Web: “Đăng 05/12 · Sửa hôm qua” hoặc “Tạo 22/12” ([quy ước](time-formatting.md)). App không có nút khiên; dải báo mở kiểm duyệt.

Hai tab, lọc và tìm theo [VDR-DESK-TABS@r1](../decisions/proposals/writing/VDR-DESK-TABS.r1.toml). Hàng tác phẩm theo
[LayoutSpec hàng bài](../domains/discovery/work-list-design.md#bàn-viết), đã duyệt trong [`VDR-DESK-TABS@r2`](../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml).

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Bản sửa chờ duyệt | “Bản sửa đang chờ duyệt” | Kèm “xem kiểm duyệt” |
| Bị từ chối | “Không được duyệt”; lý do ở màn chi tiết | |
| Chỉ mình tôi | Khóa, “Chỉ mình tôi” | |
| Chưa có bài | Tranh, “Chưa có tác phẩm nào”, Viết | |
| Khách | Khóa, “Đăng nhập để viết” | |
| Nháp chưa có tiêu đề | [Nhãn tự suy](../domains/writing/title-authority.md#tên-tác-phẩm-và-nhãn-tự-suy-1106) như Web, hoặc “Bản nháp mới” | |
| Danh sách | | “Chỉ bạn thấy danh sách này.” |

## Viết

```text
Screen #editor
  Row #top — Về Bàn viết, Gửi duyệt, Lưu, Tùy chọn
  Editor #paper — một mặt viết Markdown; vẫn sửa được khi có báo lỗi
  Toolbar #format — trên bàn phím: tiêu đề mục, đậm, nghiêng, trích dẫn, liên kết, ảnh
Sheet #submit — Dạng bài, Chủ đề, Gửi duyệt
```

Không có ô tiêu đề. Tên bài là dòng `#` ở khối đầu, theo [quy tắc của Web](../domains/writing/title-authority.md). Dòng này hiện
cỡ tiêu đề; dấu `#` chỉ hiện khi con trỏ ở trong dòng. Trang trống gợi ý “# Tiêu đề bài viết”, không ghi vào nguồn. Khi
chưa có chữ thì ẩn Gửi duyệt và Tùy chọn. Ẩn hoặc hiện dấu không được ngắt bộ gõ đang soạn.

Nút Lưu luôn có mặt: đậm khi có thay đổi, nhạt khi không còn gì để lưu. “Đã lưu” chỉ hiện sau khi tác giả bấm Lưu.

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Lưu lỗi | “Chưa lưu được”, Thử lại; giữ nguyên chữ | `Polite` |
| Gửi khi chưa có tiêu đề | Dải “Cần tiêu đề để gửi”, Thêm. Thêm chèn dòng `# ` ở đầu bài, đặt con trỏ vào đó và giữ nguyên chữ đã viết | `Polite`; nút đọc “Thêm tiêu đề” |
| Rời khi chưa lưu | “Lưu trước khi rời đi?”: Lưu và rời đi, Bỏ thay đổi, Ở lại viết | |
| Bài đã sửa nơi khác | “Bài đã được sửa ở nơi khác”, “Lưu đè sẽ thay bản đó.”: Ở lại viết, Lưu đè | |
| Bảng gửi duyệt | | Tiêu đề “Gửi duyệt”, “Chỉ mình bạn thấy cho đến khi bài được duyệt.” |
| Xóa | “Không thể hoàn tác”, Xóa | |

## Tài khoản và trang tác giả

```text
Screen #account — ảnh, bút danh, @handle; Hồ sơ, Chỉnh sửa, Cài đặt
  Region #recent — Đọc gần đây (H2), dải cuộn ngang
  Region #saved — Đã lưu (H2), Tất cả
Screen #sign-in — Email, Mật khẩu, Đăng nhập, Google, mã email, Tạo tài khoản
  Nav — Điều khoản · Quyền riêng tư, sát đáy
Screen #settings — Quyền riêng tư, Quản lý tài khoản; Chế độ màu; Điều khoản sử dụng, Chính sách quyền riêng tư; Đăng xuất
Screen #author — hồ sơ, Theo dõi, tác phẩm công khai theo hàng của Khám phá
```

Màn đăng nhập không ghi “hoặc”, “Chưa có tài khoản?” hay tiêu đề nhìn thấy; tiêu đề “Đăng nhập” và “Tài khoản” nằm ở
ngữ nghĩa. Mẫu chuyển yêu cầu mở trang Web cho host khi bấm liên kết pháp lý. Số đo và nhãn đọc theo [lối vào gọn](../domains/accounts/legal-pages-design.md#lối-vào-gọn). Mục trống ghi “Chưa có bài nào”. Thẻ đọc gần đây ghi “2 giờ trước”, nhãn đọc thêm “đã đọc”.

## Khác Web hiện hành

| Mobile | Web hiện hành | Lý do |
| --- | --- | --- |
| Nút nổi “Viết” ở Bàn viết | Thanh gợi mở “Hôm nay bạn muốn ghi lại điều gì?” | Một việc, một nút |
| Không có công tắc Công khai trong bảng gửi duyệt | Có công tắc | Gửi duyệt đã nêu ý định; Chuyển riêng tư nằm trong Tùy chọn |
| Không có Cỡ chữ trong Cài đặt | Mặc định 100% và Lớn 125% | Theo hệ thống |
| Nút Thêm khi gửi mà chưa có tiêu đề (đề xuất) | Chỉ báo lỗi | Gõ `#` trên bàn phím điện thoại phải đổi bảng ký tự |
| Có bản mới, bài ẩn: một dòng | Câu giải thích và huy hiệu | Theo quy tắc chữ |

Ba dòng đầu chủ sản phẩm đã chọn ngày 26/12/2026, riêng cho mobile; Web giữ nguyên. Bấm Gửi duyệt trong bảng gửi vẫn phải mang
ý định công khai tường minh tới [miền công bố](../domains/publication/README.md), không suy ra từ việc lưu.

## Chữ CMP hiện có cần rút khi dựng màn

Chưa sửa mã. Một phần chuỗi dùng chung nghĩa với Leptos, nên đổi cùng một PR và chạy lại kiểm đối chiếu.

| Nơi giữ chữ | Đề xuất |
| --- | --- |
| [`ProblemKind.fallbackCopy`](../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkState.kt) | Chỉ hiện câu phụ khi nó nêu việc phải làm hoặc rủi ro (`Conflict`, `Uncertain`, `Validation`); loại còn lại chỉ có tiêu đề và hành động |
| Ghi chú tải chậm trong [`VinkState.kt`](../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkState.kt) | “Vẫn đang tải…” |
| [`VinkListEnd`](../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkFeedback.kt) | Không dùng ở Khám phá và Bàn viết |
| [`VinkToggle`](../../packages/ui-system/cmp/ui/src/commonMain/kotlin/vink/ui/VinkToggle.kt) | “Chưa thực hiện được”, Thử lại |
| [`Tags.kt`](../../packages/ui-system/cmp/patterns/src/commonMain/kotlin/vink/patterns/Tags.kt) | Bỏ “vẫn được giữ…”, giữ “Thẻ này đã ngừng dùng” và gợi ý thay |
| [`ReaderCopy`](../../apps/vink-mobile/shared/src/commonMain/kotlin/vink/mobile/shared/ui/reader/ReadingLanguageCopy.kt) | Có bản mới, làm mới lỗi, bài ẩn, bài xóa, bài rút theo bảng ở mục Đọc; đổi cả tiếng Việt và tiếng Anh |

## Chưa vẽ

Đăng ký, nhập mã email, quên mật khẩu, Thông báo, chi tiết kiểm duyệt, Quyền riêng tư, chỉnh hồ sơ và danh sách
người theo dõi.
