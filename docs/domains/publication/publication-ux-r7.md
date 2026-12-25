# LayoutSpec R7 · Vòng đời tác phẩm trên Web

Hướng kỹ thuật được chọn cho [#894](https://github.com/loveoverflowcom/vink/issues/894),
07/12/2026. Nguồn trước sửa là `develop@0867ffb12ff9e812e02786b08b425071024f60a2`,
gồm thay đổi Editor #869 (PR #874). Kế thừa [Lượt xem](../work-views/design.md),
[Kiểm duyệt trong Bàn viết](../moderation/desk-moderation-design.md),
[Editor](../writing/editor-layout.md) và [Công khai tác phẩm](author-publication-design.md).

Từ 10/12/2026, [LayoutSpec R8](moderation-ux-r8.md) thay CHOICE-02 và dòng “Nhận dạng và thời gian”
(#999, `VDR-AUTHOR-REVIEW-R8@r1` `PENDING`). Các phần khác của R7 giữ hiệu lực.

## Phương án

| Lựa chọn | Hướng dùng | Đánh đổi và căn cứ |
| --- | --- | --- |
| CHOICE-01 | Giữ phép chiếu dữ liệu ở Web và tách cách hiện trong `AuthorWorkViewsMetric` | Dữ liệu đã phân biệt bốn trạng thái. Thêm presenter thứ hai sẽ lặp định dạng và vẫn phải dựa vào phạm vi phiên của Desk. Kiểm hai trạng thái số 0, dữ liệu lỗi và chuyển phiên trên cùng fixture. |
| CHOICE-02 (thay bởi R8 QĐ-01) | Khối kết quả tonal gọn, tiếp theo là dòng công khai, lời nhắn rồi metadata/lịch sử | Với bản mới bị từ chối trong khi bản trước vẫn công khai, vị trí và cỡ chữ phân biệt ngay hai sự thật. Bố cục phẳng với metadata trong disclosure giảm chiều cao ban đầu nhưng làm khó đối chiếu bản đang xem. Cả sheet và đích exact dùng `revision_review`. |
| CHOICE-03 | Heading chức năng cố định cho route có WorkId, trạng thái tại `PublicationPanel` | Luồng tạo lưu tác phẩm trước khi đi tới Editor. Mang thêm ngữ cảnh tạo qua điều hướng tạo khác biệt khi reload/Back mà không giải quyết trạng thái công khai. Kiểm mới tạo, lưu và mở lại qua cùng route. |

## Cây vùng

```text
Screen #desk
  Region #draft-results
    Row #draft-row-{WorkId}
      Region #metrics — Thấm → Nhận xét → Lượt xem
        Region #views — icon mắt + giá trị; lý do ẩn thị giác nếu cần
      Region #review-entry — Xem kiểm duyệt theo quyền hiện hành

Overlay #desk-review / Screen #exact-review
  Region #entry-heading — Kiểm duyệt và Đóng trong sheet; lối quay lại trong đích exact
  Column #desk-review-content
    Region #review-work — tên tác phẩm của đúng bản đã chọn
    Region #review-verdict — icon và kết quả trên nền tonal, nhấn mạnh nhất trong nội dung
    Region #review-publication — dòng xác nhận bản đang công khai hoặc tình trạng hiện tại
    Region #review-message — lời nhắn được phép hiện cho tác giả
    Region #review-metadata — loại bản, mã định danh, mốc gắn đúng nguồn
    Region #review-appeal — hồ sơ / ô lý do và các thao tác hiện hành
    Region #desk-review-history — các mục có ý nghĩa, đóng mặc định và mở qua Lịch sử

Screen #editor
  Region #editor-heading — Bàn viết, Chỉnh sửa tác phẩm, Quản lý tác phẩm
  Region #editor-workspace — paper / toolbar / trạng thái lưu
  Region #work-options — chủ đề, định dạng và PublicationPanel hiện hành
```

## Trạng thái

| Vùng | Dữ liệu | Cách hiện |
| --- | --- | --- |
| Lượt xem | `Counted(0)` / `NotStarted` | Mắt + 0, cùng kiểu số. DOM và chữ trợ năng phân biệt số đếm thật và chưa bắt đầu thống kê. |
| Lượt xem | `Counted(n)`, kể cả số lịch sử | Định dạng Việt, mốc “Tính từ” chỉ khi có ngày hợp lệ; giữ phạm vi tác giả và WorkId. |
| Lượt xem | Đang tải / `Unavailable` / dữ liệu thiếu hoặc lạ | Giữ kết quả còn hợp lệ của lượt đọc đúng phạm vi; nếu chưa đọc có tải nhẹ, nếu số không xác định hiện “—” và lý do trợ năng. |
| Lượt xem | `NeverPublic` | Ẩn metric, giữ ngữ nghĩa hiện hành của hàng. |
| Kiểm duyệt | Duyệt, chờ, chuyển người duyệt, từ chối, chưa gửi hoặc chưa nhận diện | Dùng nhãn kết quả hiện hành. Lời nhắn và khả năng phản đối theo đúng revision/decision và quyền đã đọc. |
| Kiểm duyệt | Pointer trỏ bản này, trỏ bản khác, không có pointer, hoặc dữ liệu chưa rõ | Tách trạng thái công khai khỏi verdict. Chỉ gắn “Đang công khai” cho bản đã đọc có pointer trỏ đúng. Quyết định cũ có nhãn riêng và ngữ cảnh công khai hiện tại. |
| Kiểm duyệt | Nhận dạng và thời gian (thay bởi R8 QĐ-02) | Dùng mã `RevisionId` và phân biệt bản chụp chưa gửi với bản đã gửi theo fact. Hiện “Thời điểm chụp bản” từ `created_at` và thêm “Thời điểm quyết định” từ `decided_at` khi có quyết định. Hai dòng giữ nhãn riêng trong sheet, đích exact và lịch sử. Giờ quyết định giữ thao tác mở giờ đầy đủ. Khi có cả hai, giờ chụp chỉ là dòng đọc. Hợp đồng hiện có không cấp ordinal gửi duyệt hoặc giờ gửi. |
| Kiểm duyệt | Lỗi, thiếu quyền, lịch sử rỗng | Lỗi tạm thời giữ nút Thử lại, lỗi quyền/đích giữ thông báo hiện hành. Không có nút Lịch sử khi không có mục. |
| Editor | WorkId đã có, đang tải hoặc lỗi có thể hiện trong khung Editor | “Chỉnh sửa tác phẩm” nhất quán trong heading và title. Chỉ hành động tạo bản thảo ở Bàn viết mang ngữ nghĩa tạo mới. Trạng thái công khai và lưu tiếp tục có owner riêng. |

Chi tiết kiểm duyệt có pointer, audience và lifecycle. Khi audience công khai nhưng
pointer trống, chi tiết nói “Chưa có bản công khai”. Nhãn “Đã ẩn” xác nhận riêng
trên Desk dựa vào `review_withdrawn`. Cờ `has_draft_changes` cũng thuộc phép chiếu Desk.
Editor lấy công khai và bản đã gửi từ PublicationPanel, với một lượt đọc do panel sở hữu.

## Bố cục và tương tác

Khối kết quả dùng `surface-container-low`, nền icon theo tone sẵn có và cỡ chữ page-title. Tên tác phẩm dùng cỡ section.
Tên tác phẩm, dòng công khai, lời nhắn và metadata dùng chung cấu trúc sáng/tối.
Metadata dùng `on-surface-variant`, chữ label và cho mã dài xuống dòng. Ở
320/390/834/1280/1440 CSS px, giữ track co giãn và thứ tự đọc trong DOM. Sheet
neo đáy dưới 760 px, cuộn riêng theo primitive; nút xuống hàng ở màn hẹp. Giữ
overlay, quyền và hành vi Đóng/Escape/Back, vị trí focus ban đầu/trả về, hành động
đích exact và biên nhận phản đối. Không thêm tab stop cho metric. Editor giữ
paper mounted qua việc lưu, IME, selection, route guard và quản lý tác phẩm #869.
Khi bảng tùy chọn docked, nhóm Bàn viết/tên màn/Quản lý co giãn theo chỗ còn lại
cạnh thanh lưu. Theo CHOICE-01 A của [#1007](https://github.com/loveoverflowcom/vink/issues/1007)
(10/12/2026, `PRODUCT_DIRECTION_CONFIRMED`), ở 1280/1440 CSS px với chữ 100%, khi thanh lưu
yên lặng tên màn nằm một dòng, cùng hàng với Bàn viết, Quản lý và thanh lưu. Ô hành động lưu
không giữ chỗ bề ngang khi trống nhưng giữ chiều cao, nên mặt giấy không nhảy. Khi một nút lưu
xuất hiện, tên màn có thể xuống dòng trong nhóm để giữ Quản lý cùng hàng. Ở vùng hẹp, hai nhóm
có thể xuống hàng.

### Gửi bản sửa từ Editor Web · [#1256](https://github.com/loveoverflowcom/vink/issues/1256)

Thanh đầu dùng bản công khai hiện tại do máy chủ trả về (`pointer`) cùng quyền Công khai.
Chỉ chọn Công khai, chờ duyệt lần đầu hoặc lưu nháp chưa đủ để hiện **Gửi bản mới**.
Nút mở thẳng phần xác nhận, đưa focus đến **Lưu và gửi duyệt** hoặc **Gửi bản mới**.
Nếu tác giả đã chọn Chỉ mình tôi, giữ lựa chọn đó và đưa focus đến lựa chọn Công khai.
Mở và đóng bảng không ghi dữ liệu. Đóng bảng trên điện thoại trả focus về nút đã mở bảng.

Chỉ xác nhận gửi mới khởi động luồng gửi duyệt hiện có. Chờ lưu xong cả chữ và thẻ,
dừng nếu tác giả sửa thêm trong khi chờ. Khi bản sửa chờ duyệt hoặc bị từ chối, độc giả
vẫn đọc bản đang đăng. Hiện lý do chặn và cách xử lý tại phần xác nhận hoặc thanh lưu.

So sánh ảnh scratch Before/After cùng fixture, viewport và theme theo #894. Ảnh
người dùng trong issue là mốc quan sát dark theme, chưa rõ build, không dùng làm
baseline pixel. Kiểm chữ 100% và stress 200%, chiều ngang không vượt vùng chứa
(dung sai 1 CSS px do làm tròn), nhãn tiếp cận, focus, chạm giả lập và reduced motion.
Mở ảnh trước khi ghi kết quả; ghi SHA và các khoảng trống theo từng phép kiểm.
