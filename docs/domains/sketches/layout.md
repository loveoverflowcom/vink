# LayoutSpec R2 · Nét

Trang này sở hữu **bố cục và cách tương tác** của Nét trên Product Web: tab Nét và thanh điều hướng, trang đọc từng
khung, chế độ đọc liền, hộp đề bài ở trang viết. Quy tắc sản phẩm ở [trang miền](README.md), quyền và vòng đời ở
[đặc tả bản thử](specification.md). Việc này thuộc [#1516](https://github.com/loveoverflowcom/vink/issues/1516).

| Chiều | Trạng thái |
| --- | --- |
| Lật khung, trang viết, điều hướng (R1) | Chủ sản phẩm chốt kiểu Xấp giấy, xấp mỏng, chạm hai lần và vuốt ngày 02/01/2027 |
| Danh sách, bộ lọc, thẻ ở trang đọc (R2) | Chủ sản phẩm chọn phương án C, dòng phụ và cách lọc ngày 02/01/2027. Số đo vẫn là `DESIGN_PROPOSED` |
| Sản phẩm | [VDR-SKETCHES@r3](../../decisions/proposals/sketches/VDR-SKETCHES.r3.toml) đã [ký](../../decisions/signoffs/sketches/VDR-SKETCHES.r3.toml) ngày 02/01/2027 |
| Triển khai | Product có [trang đọc liền](../../../apps/vink-web/src/pages/sketch.rs). Web có [danh sách và bộ lọc](../../../apps/vink-web/src/pages/sketch_list.rs) cùng bốn đích Văn đàn, Nét, Bàn viết, Cá nhân. Biểu tượng Nét còn chờ duyệt |
| Bằng chứng | Danh sách, lọc và trang đọc: [Preview](#mức-kiểm-chứng) dựng bằng component thật. Chạm hai lần và vuốt: chỉ có trên bản vẽ. Chưa thử trên điện thoại thật hay trình đọc màn hình |

**Hai mốc thiết kế.** [Canvas Nét](https://claude.ai/artifact/AnQTp1X9PNETGwgdYmHfGf) phiên bản 9 giữ cách lật khung, trang viết và
thanh điều hướng. Phải giống ở cấu trúc, thứ tự, cách lật. Trang danh sách trên canvas là phương án B dưới đây. Trang
`/sketches.html` của [App Preview](../../../apps/vink-preview/README.md) giữ danh sách, bộ lọc và trang đọc của R2. Bài, câu trích và
ảnh ở cả hai nơi là mẫu, chưa qua kiểm nguồn.

## Hướng lật đã chọn

| Hướng | Kết quả | Lý do |
| --- | --- | --- |
| A · Xấp giấy | Chọn | Mép giấy cho biết còn bao nhiêu khung. Đánh đổi: phải lật về để xem câu trước |
| B · Chồng dòng | Không chọn | Dễ đối chiếu câu cũ nhưng gần giống đọc liền, bài thơ nhanh đầy màn |
| C · Tràn màn | Không chọn | Chữ lớn nhất nhưng không cho biết còn bao nhiêu, trông giống story mạng xã hội |

## Cây vùng

```text
Nav #primary — Văn đàn · Nét · Bàn viết · (Thông báo khi phiên có quyền) · Cá nhân

Screen #sketches — /sketches, chọn một Nét để đọc
  Row #head — H1 “Nét”, dòng phụ “Chuyện văn chương do Vink biên tập”
    Action #filter — “Lọc thẻ”, chỉ có khi lọc làm danh sách ngắn lại
  Region #lead — bài mới nhất, chỉ có khi chưa lọc
    Link nhan đề → mô tả → câu mở đầu hoặc ảnh → thẻ · số khung
    Region #edges — mép xấp giấy, trang trí
  List #entries — các bài còn lại
    Entry — link nhan đề → mô tả → tối đa hai thẻ · số khung · hình nhỏ nếu có
  Region #results — thay #lead và #entries khi đang lọc
    Row #applied — H2 tên thẻ, số bài, Bỏ lọc
    List — cùng Entry
  Overlay #tag-sheet — mọi thẻ đang có bài, mỗi thẻ một link kèm số bài

Screen #sketch — /sketches/:id/:slug
  Row #top — “← Nét”, nút Đọc liền hoặc Đọc từng khung
  Region #reader — chế độ từng khung, nhận focus
    Region #sheet — tờ đang đọc
      khung mở đầu — ảnh nếu có, H1 nhan đề, chữ
      khung giữa — nhan đề nhỏ, lời tác phẩm kèm nguồn, lời ban biên tập
      khung cuối — việc ở cuối bài, bản thử luôn là “Đến lượt bạn”, đề bài, nút Viết thử
    Region #edges — mép các tờ còn lại, trang trí
  Row #turn — Trước · “2 / 4” · Tiếp
  Column #linear — chế độ đọc liền: nhan đề, ảnh, mọi đoạn, việc ở cuối bài
  Region #credits — Nguồn, Ảnh, Biên tập, AI hỗ trợ, Đính chính, Báo sai sót
  Region #tags — “Đọc tiếp theo thẻ”, mỗi thẻ một link tới danh sách đã lọc
  Region #more — “Nét khác”, hai link

Screen #write — /desk/new khi tới từ Viết thử
  Region #prompt — Đề bài, thu gọn được, kèm link “Từ Nét ‹nhan đề›”
  Region #editor — trang viết hiện có, giữ nguyên
```

Thứ tự cây cũng là thứ tự đọc và Tab. `#tags` và `#more` chỉ dẫn tới Nét, không dẫn tới tác phẩm thành viên.

## Ba phương án danh sách

Cả ba dùng cùng bài mẫu, cùng bộ lọc và cùng bề rộng. Trạng thái khó chung là sáu bài không có ảnh, nhan đề dài, chữ 200%.

| | A · Mục lục | B · Lưới thẻ | C · Bài mở đầu |
| --- | --- | --- | --- |
| Cấu trúc | Một cột, mỗi bài là một hàng chữ lớn | Lưới hai đến ba cột, mỗi bài một thẻ màu | Bài mới nhất trên một tờ giấy lớn, các bài sau là hàng chữ |
| Không có ảnh | Đẹp, vì vốn là chữ | Yếu. Màu nền phải gánh phần hình, sáu ô màu cạnh nhau tranh nhau | Đẹp. Câu mở đầu của bài thay cho ảnh |
| 1 bài | Trống trải | Một ô lẻ loi | Tự nhiên, trang như một tờ báo một bài |
| 3 bài | Tốt | Đủ một hàng | Tốt |
| 6 bài | Tốt, quét nhanh | Tốt khi có ảnh | Tốt |
| Nhiều bài | Tốt nhất | Dài và khó quét vì mắt phải đi ngang rồi xuống | Tốt, phần sau chính là A |
| Chữ 200%, nhan đề dài | Ổn | Thẻ cao thấp lệch, về một cột thì mất ưu thế | Ổn |
| Dấu ấn riêng | Thấp, giống danh sách Văn đàn | Cao nhưng dễ giống bảng điều khiển | Cao. Mép giấy báo trước cách đọc bên trong |
| Nền màu trên trang | Không | Mỗi bài một nền | Một |

**Chọn C.** Một điểm nhấn rõ, phần còn lại yên. Nó đứng được với một bài và không cần ảnh, hai điều bản thử sẽ gặp ngay. Khi
danh sách dài ra, phần dưới lớn lên như A mà không phải vẽ lại. Đánh đổi: bài thứ hai trở đi kém nổi bật hơn so với B.

Khi đang lọc, cả ba phương án đều dùng hàng chữ. Người đọc đang tìm, nên trang bỏ bài mở đầu và cho thấy ngay kết quả.

## Bộ lọc thẻ

| Vùng | Quy tắc |
| --- | --- |
| Khi nào có nút | Có ít nhất hai thẻ có bài, và có thẻ cho ra ít bài hơn cả danh sách. Một bài có ba thẻ thì không hiện nút |
| Thẻ trên mỗi bài | Tối đa hai, theo thứ tự người soạn. Đang lọc mà thẻ đó đứng sau thì đưa lên đầu, để thấy vì sao bài có mặt |
| Chạm thẻ trên bài | Lọc theo thẻ đó. Chạm nhan đề hoặc mô tả thì mở bài |
| `#tag-sheet` | Dùng `Dialog` kiểu tấm trượt như “Lọc thẻ” của Văn đàn. Một cột dưới 760 px, hai cột từ 760 px. Thẻ nhiều bài đứng trước, rồi theo nhãn |
| Số thẻ lớn | Tấm cuộn được, không xếp hàng chip lên trang. Ô tìm thẻ chỉ thêm khi vượt khoảng 40 thẻ |
| Chọn | Mỗi lần một thẻ. Chọn xong tấm đóng, URL đổi, focus tới H2 kết quả |
| Bỏ lọc | Nút cạnh tên thẻ và dòng “Tất cả” đầu tấm. Về danh sách đầy đủ, focus ở nút Lọc thẻ |
| Tắt JavaScript | Thẻ trên bài là link thật nên vẫn lọc được. Nút Lọc thẻ không hiện |

Bỏ hàng tab hoặc chip cố định trên đầu trang. Với sáu bài mẫu đã có 13 thẻ, hàng đó dài hơn cả danh sách.

## Dòng phụ

Bỏ “Bài đọc ngắn về nghề viết” vì Nét không còn chỉ nói về nghề viết. Không để trống, vì người mới không đoán được “Nét” là gì.
Dùng “Chuyện văn chương do Vink biên tập”. Nó nói đúng điều khác với Văn đàn: ai viết.

## Kích thước và co giãn

Mốc chuyển dùng chung với [vỏ Web](../../design-system/application-layout.md#3-shell-rail-và-thanh-dưới): 760 px và 1100 px. Bố cục theo bề rộng vùng chứa, không theo
loại thiết bị.

| Vùng | Dưới 760 px | 760–1099 px | Từ 1100 px |
| --- | --- | --- | --- |
| `#primary` | Thanh dưới. Ẩn khi đọc một Nét hoặc viết | Rail 96 px | Rail 220 px. Khi đọc hoặc viết thu còn 96 px |
| `#lead` | Hết bề rộng trừ gutter, chữ trên, câu mở đầu dưới | Hai cột, câu mở đầu hoặc ảnh ở bên phải | Hai cột, cả danh sách tối đa 1040 px |
| `#entries`, `#results` | 1 cột | 1 cột | 2 cột, khoảng cách 48 px. Về 1 cột khi chữ lớn |
| `#sheet` | Hết bề rộng trừ gutter 16 px, ảnh trên chữ dưới | Ảnh trên chữ dưới | Tối đa 1280 px. Khung mở đầu có ảnh 42% bên trái, chữ bên phải |
| `#turn` | Cố định ở đáy, mỗi nút ít nhất 48 px | Ngay dưới xấp | Ngay dưới xấp |
| `#linear` | Hết bề rộng trừ gutter | Tối đa 672 px | Tối đa 672 px |
| `#prompt` | Trên vùng viết | Trên vùng viết | Trên vùng viết, không đổi bảng bên |

- **Chữ lớn trên điện thoại:** lề trong của tờ không lớn theo chữ, tối đa 7% bề rộng màn. Khi vùng đọc hẹp hơn 22 rem, `#turn` thôi dính
  đáy, số khung lên trên và hai nút chia đôi hàng, dưới 11 rem thì mỗi nút một hàng. Nút Lọc thẻ xuống dưới H1 khi không đủ chỗ.
  Không chữ nào bị bẻ giữa từ.
- 1040 px và 1280 px là ngoại lệ của `size.page-column`, theo r3 B9.
- Tờ đọc và `#lead` bo `radius.xl` 28 px. Hàng bài không có nền nên không bo. Hình nhỏ bo `radius.lg`.
- H1 dùng `type.headline`, nhan đề của `#lead` dùng `type.display`, nhan đề của hàng dùng `type.title`. Không có cỡ chữ riêng cho Nét.
- Các hàng cách nhau bằng khoảng trống. Không dùng đường kẻ, viền hay bóng.
- **Xấp giấy mỏng:** mỗi mép lộ 4 px và thụt thêm 9 px mỗi bên. Còn ba tờ thì cả xấp dày 12 px. Số mép bằng số khung
  còn lại, khung cuối không còn mép. Bài có hơn bốn khung vẫn hiện tối đa ba mép.
- Khung cuối trên điện thoại thấp hơn các khung khác để `#credits` ló ra bên dưới.

## Màu, chữ và hình

| Vùng | Nền / chữ |
| --- | --- |
| Trang, rail, thanh dưới | `bg-page` / `on-surface` |
| `#lead` và các tờ của một bài | Một trong ba cặp `primary-container`, `secondary-container`, `tertiary-container`, suy từ ID bài. Không theo thẻ hay loại nội dung |
| Hàng bài | Không có nền riêng, `on-surface` và `on-surface-variant` |
| Tờ chỉ có lời ban biên tập | `bg-content` / `on-surface` |
| Khung cuối, đề bài | `tertiary-container` / `on-tertiary-container` |
| Nút Tiếp, Viết thử | `primary` / `on-primary` |

- Sáng và tối dùng cùng cấu trúc.
- Màu của bài ở danh sách và ở trang đọc là một, để người đọc nhận ra mình vừa mở tờ nào. Chỉ ba cặp nên hai bài có thể trùng màu.
- Chữ văn chương dùng phông đọc, nhãn dùng phông giao diện. Giữ nguyên dấu, xuống dòng và khổ thơ. Dòng thơ dài xuống
  dòng thì thụt treo 1,25 em.
- Ảnh là tùy chọn. Không có ảnh hoặc ảnh lỗi thì câu mở đầu đứng vào chỗ đó, không để khung trống hay biểu tượng ảnh vỡ. Ảnh có
  mô tả thay thế.
- Hình trang trí và `#edges` ẩn với trình đọc màn hình.
- Biểu tượng Văn đàn là sách mở, để không lẫn với bong bóng của Nhận xét. Biểu tượng Nét còn mở. Cả hai chưa có trong
  [danh mục chung](../../../packages/ui-system/shared/icons.json), thêm đủ cặp nét viền và tô đặc theo
  [đặc tả biểu tượng](../../design-system/README.md#biểu-tượng).

## Trạng thái

| Trạng thái | Tab Nét | Trang đọc | Hộp đề bài |
| --- | --- | --- | --- |
| Đang tải | Khung xương của thẻ sau 300 ms | Khung xương của tờ sau 300 ms | Không giữ chỗ, trang viết dùng được ngay |
| Rỗng | “Chưa có Nét nào” và lối sang Văn đàn | Không áp dụng | Không có hộp |
| Lọc không ra bài | Chỉ gặp qua link cũ: “Không có Nét nào mang thẻ này” và nút Xem mọi Nét | Không áp dụng | Không có hộp |
| Lỗi kết nối | “Chưa tải được danh sách Nét”, nút Thử lại | “Chưa mở được Nét này”, nút Thử lại | Không có hộp |
| Đã rút hoặc ID lạ | Không còn trong danh sách, thẻ chỉ của bài đó cũng biến mất | “Không tìm thấy Nét này”, trả 404, lối về Nét | Không có hộp |
| Chưa đăng nhập | Đọc bình thường | Đọc bình thường | “Đăng nhập để viết”, đăng nhập xong về đúng đề bài |
| Tắt JavaScript | Danh sách và link dùng được | Hiện bản đọc liền đầy đủ, không có nút lật | Theo trang viết hiện có |

Lỗi dùng `role="alert"`, rỗng dùng `role="status"`. Hai trạng thái không dùng chung câu chữ.

## Lật khung

### Cách điều khiển

| Cách | Khung sau | Khung trước | Áp dụng |
| --- | --- | --- | --- |
| Nút | Tiếp | Trước | Mọi thiết bị, cách chính |
| Phím | `→` | `←` | Focus nằm trong `#reader` hoặc `#turn` |
| Chạm hai lần | 40% bên phải của tờ | 40% bên trái của tờ | Cảm ứng, bút |
| Vuốt | Kéo sang trái | Kéo sang phải | Cảm ứng, bút |

Mỗi thao tác lật đúng một khung. Khung đầu không lùi, khung cuối không vòng lại và không mở Nét khác.

### Chạm hai lần

- Hai lần chạm cùng một bên, cách nhau tối đa 300 ms và 40 px. Dải 20% ở giữa không nhận.
- Một lần chạm không làm gì và không có độ trễ cho nút. Lần chạm thứ ba bắt đầu một cặp mới.
- Lật được thì mép vừa chạm lóe mũi tên trong 420 ms. Ở khung đầu hoặc cuối, tờ chỉ nhích 12 px rồi về chỗ.
- Bỏ qua khi chạm vào link hoặc nút, khi đang phóng to, khi đang chọn chữ.
- Chuột nhấp đúp vẫn chọn một từ như thường lệ.

### Vuốt

- Khóa kéo ngang khi ngón tay đi quá 10 px và quãng ngang lớn hơn 1,35 lần quãng dọc. Ngược lại thì nhường cuộn dọc.
- Tờ đi theo ngón tay cả ngang lẫn dọc và nghiêng dần, tối đa 7 độ. Tờ dưới nhích từ 96,5% lên đủ cỡ.
- Thả ra khi đã kéo ít nhất 30% bề rộng tờ và không dưới 88 px, hoặc vuốt nhanh từ 0,45 px/ms và ít nhất 28 px, thì lật.
  Tờ bay tiếp theo hướng đang kéo. Chưa đủ, hoặc ngón tay đang quay ngược lại, thì tờ về chỗ cũ.
- Kéo sang phải thì tờ trước từ cạnh trái đặt lại lên trên và thẳng dần.
- Ở khung đầu hoặc cuối, tờ nhích tối đa 26 px.
- Bắt đầu trong 24 px sát mép màn thì bỏ qua, để dành cho cử chỉ Quay lại.
- Hệ thống hủy cử chỉ, hoặc có ngón thứ hai chạm vào, thì luôn về khung cũ.
- Đang phóng to thì tắt vuốt và chạm hai lần để người đọc kéo xem chữ.

### Chuyển động

| Chuyển động | Thời lượng | Ghi chú |
| --- | --- | --- |
| Lật tới | 320 ms, `duration.medium` | |
| Lật về | 260 ms | Số mới, chưa có token |
| Trả tờ về chỗ cũ | 220 ms | Số mới, chưa có token |
| Đổi số khung, đổi chế độ đọc | 160 ms, `duration.short` | |

- **Nút và phím, dưới 1100 px:** tờ cũ trượt thẳng ra ngoài, không nghiêng. Từ 1100 px: tờ cũ nhích 76 px và tan trong
  100 ms, sau đó chữ mới hiện trong 180 ms. Hai lớp chữ không cùng hiện.
- Mọi chuyển động dùng `ease.emphasized`. Đây là ngoại lệ của quy tắc dùng `ease.spatial` cho vị trí, vì tờ có chữ đọc
  không nên nảy.
- Chỉ đổi `transform` và `opacity` cho tờ. Số khung cập nhật ngay khi lật, không khóa nút. Bấm tiếp hoặc đổi ý giữa chừng
  thì tờ chạy tiếp từ chỗ đang đứng.
- Giảm chuyển động: đổi khung ngay, không trượt, không lóe mũi tên. Khi kéo, tờ vẫn theo ngón tay.

### Focus và trình đọc màn hình

- Nút ở khung đầu và cuối dùng `aria-disabled`, không dùng `disabled`, để giữ focus. Nếu focus nằm trong tờ vừa rời
  (ví dụ Viết thử) thì chuyển về `#reader`.
- Bỏ qua mũi tên đi kèm Alt, Ctrl, Cmd hoặc Shift.
- Vùng `aria-live="polite"` đọc “Khung 2 trên 4”. Các tờ khác ẩn khỏi cây trợ năng và thứ tự Tab.
- Chạm hai lần là thao tác kích hoạt của TalkBack và VoiceOver. Khi trình đọc màn hình bật, người đọc dùng nút.

### Đổi chế độ và quay lại

- Từ khung 2 chọn Đọc liền thì tới đúng đoạn 2. Chọn Đọc từng khung thì về đoạn đang đọc.
- Mở một Nét từ danh sách rồi quay lại thì về đúng bộ lọc, vị trí cuộn và focus ở bài vừa mở.
- Mỗi lần đổi thẻ là một mục lịch sử. Lật khung thì không.
- Quay lại từ trang viết thì về đúng Nét, đúng khung, không chạy lại các lần lật.

## Điều cần giữ

| ID | Điều kiện | Cách đo |
| --- | --- | --- |
| NET-INV-01 | Ở 320 CSS px và chữ 200%, trang không cuộn ngang, nhãn điều hướng đọc được, vùng chạm không chồng nhau | Số đo phần tử |
| NET-INV-02 | Vùng chạm của nút và link từ 48 CSS px theo mỗi chiều. Link nhan đề trên hàng bài thì phủ cả hàng | Số đo phần tử |
| NET-INV-03 | Chữ của từng khung giống hệt ở hai chế độ, gồm dấu, xuống dòng và khổ thơ | So văn bản |
| NET-INV-04 | Trong lúc lật, chữ cũ và chữ mới không cùng hiện chồng nhau từ 1100 px | Độ mờ theo từng khung hình |
| NET-INV-05 | Hủy vuốt bằng mọi cách đều giữ nguyên khung | Ca thao tác |
| NET-INV-06 | Chữ thường đạt tương phản từ 4,5:1 trên mọi nền thẻ, sáng và tối | Đo theo token |
| NET-INV-07 | Danh sách không có khung ảnh trống khi bài không có ảnh hoặc ảnh lỗi | Số đo phần tử |
| NET-INV-08 | Bảng lọc chỉ gồm thẻ của bài trong danh sách. Số bài cạnh thẻ bằng số bài hiện ra khi chọn | So dữ liệu |
| NET-INV-09 | Đổi tên hoặc thêm thẻ không đổi bố cục, màu hay cách đọc của bài | So kết quả dựng |
| NET-INV-10 | Ở chữ 200%, không từ tiếng Việt nào bị tách sang hai dòng | Số dòng của từng từ |

## Mức kiểm chứng

**Preview `/sketches.html`, danh sách, lọc và trang đọc.** Dựng bằng component của `vink-ui`, đo bằng Chrome trên Linux
ngày 02/01/2027. Log và ảnh ở [#1516](https://github.com/loveoverflowcom/vink/issues/1516).

| Đã đo | Kết quả |
| --- | --- |
| 10 trang × 5 bề rộng (320, 390, 834, 1280, 1600 px) × 3 cỡ chữ (100, 125, 200%) | Không cuộn ngang, không chữ bị cắt hay bẻ giữa từ, vùng chạm từ 48 px và không chồng nhau |
| Tương phản chữ thấp nhất | 5,79:1 ở giao diện sáng, 7,47:1 ở giao diện tối |
| Lọc, bỏ lọc, Esc, số bài cạnh thẻ, focus sau mỗi bước | Đúng |
| Quay lại bằng trình duyệt và bằng nút “Nét” | Về đúng bộ lọc, chỗ cuộn và bài vừa mở |
| Chữ ở hai cách đọc của bốn bài, gồm thơ và một nhan đề Unicode tách dấu | Giống hệt nhau |
| Đang tải, rỗng, lỗi mạng rồi Thử lại, thẻ lạ, bài lạ, ảnh lỗi, giảm chuyển động | Đúng |

Cỡ chữ 200% được giả lập bằng cỡ chữ gốc của trang, không phải phóng to của trình duyệt. Nhãn “Bàn viết” và “Cá nhân” của thanh dưới dùng chung sát
nhau ở 390 px và chữ 200%. Đây là điểm của component chung, cần xét ở [#1522](https://github.com/loveoverflowcom/vink/issues/1522). Preview chưa có chạm hai lần, vuốt, giữ
đoạn khi đổi sang đọc liền, khung xương trễ 300 ms và trang viết.

**Canvas, cách lật.** Bản vẽ phiên bản 9 được thử bằng Chrome trên Linux ngày 02/01/2027, với sự kiện cảm ứng giả lập. Nút, phím, chạm hai
lần, vuốt, hủy vuốt, bấm nhanh, focus, giảm chuyển động và đổi chế độ đều đúng như trên. Các khung ở 320, 390, 834, 1280 và
1600 px không cuộn ngang. Trên canvas, nút Đọc liền và bộ lọc cao 44 px, vài nút định dạng
ở trang viết còn thấp hơn. Bản chạy phải đạt NET-INV-02.

Cả hai kết quả chỉ minh họa thiết kế, không thay cho nghiệm thu trên Product. Còn thiếu:

- Điện thoại thật: ngưỡng vuốt, khoảng chờ chạm hai lần, va chạm với cử chỉ Quay lại.
- VoiceOver, TalkBack và NVDA.
- Phóng to bằng hai ngón rồi kéo xem.

## Còn mở

| Câu hỏi | Người quyết | Cần trước |
| --- | --- | --- |
| `ImageFrame` dùng chung hiện “Không tải được ảnh” khi lỗi. Nét cần một chỗ để câu mở đầu đứng thay | Kỹ thuật | [#1519](https://github.com/loveoverflowcom/vink/issues/1519) |
| Biểu tượng Nét | Chủ sản phẩm | [#1522](https://github.com/loveoverflowcom/vink/issues/1522) |
| Ngưỡng vuốt và khoảng chờ chạm hai lần sau khi thử máy thật | Kỹ thuật | [#1520](https://github.com/loveoverflowcom/vink/issues/1520) |
| Token cho 260 ms, 220 ms, bo 24 px và cặp nền tối | Kỹ thuật | #1520 |
