# Màn mobile CMP · Khám phá, Đọc, Bàn viết, Viết, Tài khoản

LayoutSpec r1, 26/12/2026 · liên quan [#1104](https://github.com/loveoverflowcom/vink/issues/1104),
[#1117](https://github.com/loveoverflowcom/vink/issues/1117) ·
[canvas Vink Mobile](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws) (riêng tư, chủ sản phẩm mở được)

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Ngày 26/12/2026 chủ sản phẩm chọn hướng A cho Khám phá, chữ đặt thẳng trên nền trang, và yêu cầu bỏ hoặc rút chữ thừa, chuyển phần chỉ trình đọc màn hình cần sang cây ngữ nghĩa. Phần còn lại là `DESIGN_PROPOSED`. |
| Mốc thị giác | `NO_APPROVED_REFERENCE`. Chọn hướng chưa phải duyệt ảnh chuẩn. |
| Triển khai | Chưa có mã cho đặc tả này. App mobile hiện chưa có đăng nhập, Bàn viết và gửi nhận xét, nên bốn màn sau mô tả giao diện đích. |
| Kiểm chứng | Bản bấm thử HTML chạy qua trong Chromium ở 390 px. CMP, máy thật, TalkBack và VoiceOver là **NOT_RUN**. |

Quyền, nghĩa trạng thái và quy tắc lưu thuộc [các miền](../domains/README.md). Trang này chỉ sở hữu bố cục và chữ
trên mobile. Bài, tác giả và số liệu trên canvas đều là mẫu.

## Quy tắc chữ trên màn

| Xử lý | Khi nào | Ví dụ |
| --- | --- | --- |
| Bỏ | Lặp lại tiêu đề, nhãn nút hoặc điều đang thấy; trấn an chung chung; lời mời chen vào nội dung | “Thử một từ khóa khác.” dưới “Không tìm thấy kết quả” |
| Chuyển sang ngữ nghĩa | Người nhìn hiểu từ vị trí hoặc biểu tượng, người nghe thì không | Mũi tên và tên trên màn; nhãn đọc “Đang trả lời Lê Mai” |
| Giữ trên màn | Lỗi, lý do bị chặn, việc phải làm, hậu quả không hoàn tác được, trạng thái duyệt | “Thêm tiêu đề để gửi”, “Không thể hoàn tác” |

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
rơi xuống dưới tên tác giả, không cắt nhan đề. Ô nhập có viền tương phản từ 3:1 với nền.

Nhan đề là liên kết duy nhất tới bài, vùng chạm phủ cả hàng. Nút Sửa và Bỏ lưu nằm trên lớp đó và có tên riêng
kèm nhan đề.

## Khám phá và Tìm

```text
Screen #discover
  Row #top — logo, Khám phá (H1), Tìm kiếm
  Row #active-tag — thẻ đang lọc, bấm để bỏ; vắng khi không lọc
  List #works — chữ thẳng trên nền, cách nhau bằng một nét mảnh
    Item — dạng bài · ngày / nhan đề / trích đoạn, giữ dòng thơ / tác giả, Thấm, nhận xét, lượt xem
Screen #search
  Form #query — Quay lại, ô tìm, Xóa chữ, Tìm
  Region #browse — khi ô trống: Dạng bài, Chủ đề
  Row #scope — khi có từ khóa: Tất cả, Tác phẩm, Tác giả
  List #results — H2 theo nhóm, đánh dấu chữ khớp
```

Thẻ lọc nằm trong màn Tìm, chưa có hộp bộ lọc riêng trên mobile (đề xuất). Ít bài thì chỉ hiện các bài đang có. Hết danh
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
  Row #tabs — Đã đăng, Bản nháp kèm số; Lọc và sắp xếp, ở Bản nháp chỉ còn Sắp xếp
  List #works — thẻ bg-content, bo 20, cách 8
    Item — dạng bài · ngày / nhan đề / trích đoạn / số liệu khi đã đăng; Sửa
    Row #review — trạng thái duyệt, cả dải mở chi tiết
  Fab #write — Viết
```

Hai tab, lọc và tìm theo [VDR-DESK-TABS@r1](../decisions/proposals/writing/VDR-DESK-TABS.r1.toml).

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Bản sửa chờ duyệt | “Bản sửa đang chờ duyệt” | Kèm “xem kiểm duyệt” |
| Bị từ chối | “Không được duyệt”; lý do ở màn chi tiết | |
| Chỉ mình tôi | Khóa, “Chỉ mình tôi” | |
| Chưa có bài | Tranh, “Chưa có tác phẩm nào”, Viết | |
| Khách | Khóa, “Đăng nhập để viết” | |
| Danh sách | | “Chỉ bạn thấy danh sách này.” |

## Viết

```text
Screen #editor
  Row #top — Về Bàn viết, Gửi duyệt, Lưu, Tùy chọn
  Column #paper — tiêu đề, nội dung; vẫn sửa được khi có báo lỗi
  Toolbar #format — trên bàn phím: tiêu đề mục, đậm, nghiêng, trích dẫn, liên kết, ảnh
Sheet #submit — Dạng bài, Chủ đề, Gửi duyệt
```

Nút Lưu luôn có mặt: đậm khi có thay đổi, nhạt khi không còn gì để lưu. “Đã lưu” chỉ hiện sau khi tác giả bấm Lưu.

| Trạng thái | Trên màn | Ngữ nghĩa |
| --- | --- | --- |
| Lưu lỗi | “Chưa lưu được”, Thử lại; giữ nguyên chữ | `Polite` |
| Gửi thiếu tiêu đề | “Thêm tiêu đề để gửi” dưới ô tiêu đề | Gắn với ô, đưa focus về ô |
| Rời khi chưa lưu | “Lưu trước khi rời đi?”: Lưu và rời đi, Bỏ thay đổi, Ở lại viết | |
| Bài đã sửa nơi khác | “Bài đã được sửa ở nơi khác”, “Lưu đè sẽ thay bản đó.”: Ở lại viết, Lưu đè | |
| Bảng gửi duyệt | | Tiêu đề “Gửi duyệt”, “Chỉ mình bạn thấy cho đến khi bài được duyệt.” |
| Xóa | “Không thể hoàn tác”, Xóa | |

## Tài khoản và trang tác giả

```text
Screen #account — ảnh, bút danh, @handle; Hồ sơ, Chỉnh sửa, Cài đặt
  Region #recent — Đọc gần đây (H2), dải cuộn ngang
  Region #saved — Đã lưu (H2), Tất cả
Screen #sign-in — tên đăng nhập, mật khẩu, Đăng nhập; Google, mã email; Tạo tài khoản
Screen #settings — Quyền riêng tư, Quản lý tài khoản; Chế độ màu, Cỡ chữ; Đăng xuất
Screen #author — hồ sơ, Theo dõi, tác phẩm công khai theo hàng của Khám phá
```

Màn đăng nhập không ghi “hoặc”, “Chưa có tài khoản?” hay tiêu đề nhìn thấy; tiêu đề “Đăng nhập” và “Tài khoản” nằm ở
ngữ nghĩa. Mục trống ghi “Chưa có bài nào”. Thẻ đọc gần đây ghi “2 giờ trước”, nhãn đọc thêm “đã đọc”.

## Khác Web hiện hành

| Mobile đề xuất | Web hiện hành | Lý do |
| --- | --- | --- |
| Nút nổi “Viết” ở Bàn viết | Thanh gợi mở “Hôm nay bạn muốn ghi lại điều gì?” | Một việc, một nút |
| Không có công tắc Công khai trong bảng gửi duyệt | Có công tắc | Gửi duyệt đã nêu ý định; Chuyển riêng tư nằm trong Tùy chọn |
| Có bản mới, bài ẩn: một dòng | Câu giải thích và huy hiệu | Theo quy tắc chữ |

Dòng thứ hai chạm tới cách tác giả bày tỏ ý định công khai. Trước khi viết mã, chủ sản phẩm cần chốt nó theo
[miền công bố](../domains/publication/README.md).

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
