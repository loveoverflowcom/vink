# LayoutSpec R4.4 · Kiểm duyệt trong Bàn viết

Trạng thái thiết kế `DESIGN_PROPOSED`, phạm vi [#477](https://github.com/loveoverflowcom/vink/issues/477).
Kế thừa [R4.3 §5.3](../../design-system/application-layout.md#53-thẻ-tác-phẩm), dựa trên mã tại `82dd51b` và
LayoutSpec kiểm duyệt R1. Drive và Canvas của issue
chưa được xem. DQ-05 và DQ-10 vẫn `OPEN`.

Từ 07/12/2026, [LayoutSpec R7](../publication/publication-ux-r7.md) sở hữu thứ tự kết quả, công khai, lời nhắn và metadata/lịch sử trong sheet và đích exact. Từ 10/12/2026, [LayoutSpec R8](../publication/moderation-ux-r8.md) (#999) thay thứ tự đó bằng kết quả trước, bỏ mã bản và nhãn giờ kỹ thuật, thêm bước Xem xét lại, quyết định cũ và màn Bản đã gửi. Các delta bên dưới giữ bối cảnh lịch sử.

## Ý định và cây vùng

- `desk` → `draft-results` → một `draft-row-{WorkId}`. Giữ nhan đề, thời gian, tối đa
  ba nhãn sự thật có icon và cụm số liệu **Thấm → Nhận xét → Lượt xem** (đã bỏ nút/link “Đọc”
  theo delta 25/11 `D-02`, #323/#514 — xem [LayoutSpec Lượt xem r3](../work-views/design.md)). Hành động
  “Xem kiểm duyệt” (Text có icon `verified-user-outline` theo #810) đứng cạnh liên kết mở bản thảo khi có
  ngữ cảnh hoặc chưa xác nhận được ngữ cảnh. Tên truy cập bao gồm tên tác phẩm.
- `desk-review` → tiêu đề “Kiểm duyệt” và nút Đóng → `desk-review-content` → tên/“Bản N · giờ”
  → một khối kết luận (trạng thái, lời nhắn, bản đang công khai, hồ sơ) → ô lý do khi đang soạn
  → lịch sử khi mở → hàng nút `[Lịch sử] [Xem xét lại]`. Nút Lịch sử chỉ có khi phép chiếu còn mục.
- Bản hiện tại trong hộp thoại mặc định ưu tiên ý định gửi duyệt, sau đó đến bản công khai,
  rồi bản chụp gần nhất. Trạng thái “Đang công khai” gắn với pointer. Khi mở đích quyết định
  cụ thể, hiển thị đúng bản và số quyết định, kể cả khi quyết định đã được thay thế.
- Giữ token bề mặt và kiểu chữ R4.3. Hộp thoại tái dùng `DialogKind::Sheet` của Vink,
  canh giữa trên desktop và neo đáy dưới 760 px. Chữ dài có thể xuống dòng, nội dung cuộn
  trong giới hạn của overlay, các nút xuống hàng khi thiếu chỗ. Mục tiêu tại 320/390/1024/1440 px,
  sáng/tối, chữ 100/150% và stress 200% là không cuộn ngang và vẫn tới được nút Đóng.

## Bảng trạng thái thiết kế

| Dữ liệu mẫu | Thẻ theo Desk R5 | Chi tiết |
| --- | --- | --- |
| Riêng tư, chưa có bản gửi | Chỉ mình tôi, ẩn nút kiểm duyệt khi đã xác nhận | Liên kết trực tiếp hiện “Chưa có bản gửi để xem” |
| Đã chụp và chưa gửi | Ẩn nút khi chỉ có bản chưa gửi. Hiện nút nếu bản cũ có lịch sử | Bản chưa gửi duyệt cùng lịch sử hiện có |
| R1 công khai, R2 pending | Có bản công khai và bản mới chờ duyệt | Mở R2. R1 nằm trong lịch sử, vẫn là bản đang công khai |
| R1 công khai, R2 needs admin | Có bản công khai và bản mới chuyển người duyệt | Mở R2. Không có yêu cầu tác giả thao tác |
| R1 công khai, R2 bị từ chối | Có bản công khai và bản mới bị từ chối | Lý do dài xuống dòng. Chỉ hiện nút xem xét khi máy chủ cho phép |
| Đã được duyệt, pointer trống | Chưa có bản công khai | Quyết định duyệt. Trạng thái công khai vẫn lấy từ pointer |
| Đã rút/ẩn hoặc quyết định cũ | Nhãn đời sống từ read-model | Quyết định theo đúng số phiên bản. Hồ sơ cũ nằm cùng quyết định |
| Hồ sơ mở, giữ, đảo, đóng | Nhãn kiểm duyệt từ read-model | Hồ sơ và lý do kết luận nếu có; receipt phân biệt ghi nhận mới với đã có |
| Trạng thái mới chưa biết | Nhãn chưa rõ theo read-model | Trạng thái chưa nhận diện. Không suy ra được duyệt |
| Đang tải, lỗi mạng, sai đích hoặc mất quyền | Danh sách vẫn do Desk quản lý | Đang đọc; “Thử lại” khi đọc lỗi tạm thời; thông báo riêng cho đích không thể mở |

## DecisionMap và tương tác

| Lựa chọn kỹ thuật | Dùng trong PR | Căn cứ |
| --- | --- | --- |
| CHOICE-01 | Hộp thoại/sheet thay vì mở rộng hàng | Primitive hiện có quản lý Escape, focus, nền inert và cuộn. Chi tiết dài dùng disclosure ngay trong overlay, không đẩy hàng khỏi vị trí. |
| CHOICE-02 | URL chuẩn `/ban-viet?review={WorkId}`; đích quyết định thêm `revision={RevisionId}&decision={DecisionVersion}` | URL tra đích độc lập với danh sách đã tải. URL cũ chuyển đến URL chuẩn. Mở từ thẻ thêm một mục history, Đóng/Escape đi Back. Đóng liên kết trực tiếp thay URL bằng Bàn viết. |
| Dữ liệu chi tiết | Đọc theo nhu cầu trong phạm vi tác giả | Một snapshot gồm trạng thái công khai, lịch sử quyết định duyệt/từ chối và hồ sơ phản đối. Lịch sử dùng cùng phép chiếu lý do dành cho tác giả của Gateway thông báo. |

Focus ban đầu vào tiêu đề hộp thoại. Khi đóng, primitive trả focus về nút đã mở;
Bàn viết dùng tiêu đề làm đích khi nút đó không hiện diện. Tìm/sắp xếp/phân trang không phụ thuộc
query chi tiết. Với Editor, dùng link thật để đi qua leave guard sẵn có. Không tự cuộn tới
nội dung khi dữ liệu async về. Giữ lời báo dựa trên receipt, trạng thái hồ sơ và quyền tại server.

### Đối chiếu sau khi gửi phản đối (#555)

Mở lại chi tiết tạo lượt đọc mới theo phiên và đích. Sau khi gửi, kể cả khi mất phản hồi
hoặc quyết định đã đổi, sheet đọc lại hồ sơ hiện tại. Nút “Thử lại” chỉ hiện cạnh lỗi đọc
có thể phục hồi và chỉ gửi GET. Mỗi POST cần một lần nhấn rõ ràng trên quyết định đủ điều kiện.

### Delta yêu cầu xem xét lại (#732)

Desk và URL exact từ Thông báo dùng cùng hộp thoại và cùng vùng tương tác. Sau kết quả,
lời nhắn và trạng thái công khai, đặt textarea “Lý do (không bắt buộc)” trước nút
“Yêu cầu xem xét lại” khi quyết định đủ điều kiện. Giữ chữ trong cùng phiên và đúng
đích khi lỗi có thể phục hồi. Không gửi khi IME còn tổ hợp. Khi ghi nhận, vùng hiển thị
“Đã ghi nhận · Đang xem xét”; sau kết luận, hiển thị kết quả và lý do của người duyệt,
tách khỏi lý do tác giả. Hộp thoại giữ lịch sử và phép chiếu pointer từ App. Đóng/Escape,
Back và trả focus theo quy tắc trên; xử lý chữ dài, sáng/tối và cỡ chữ 200% với bề mặt,
cuộn và wrapping hiện có. Hồ sơ đã nộp không có hủy riêng hay thời hạn xử lý.

## HOW và WHY

Trước #477, PR #170 bổ sung `AuthorReviews`, tải publication state và hồ sơ phản đối cho một
tác phẩm, mở từ PublicationPanel. R1 chọn trang riêng để có đủ chiều rộng cho snapshot/lý do
và giữ Back bằng URL thật. Từ mã có thể thấy tác giả phải đi qua Editor để tìm chi tiết.
Sau #214 và #410, Desk đã có hàng theo WorkId cùng các trục trạng thái, nên hàng đó trở thành
điểm vào tự nhiên. Phần quyết định/hồ sơ vẫn gắn từng revision. Việc gộp bề mặt không đổi đối tượng
nghiệp vụ. Các luật hiện có theo ADM-04@r1, ADM-06@r1, O-17@r2 và NOTIF-03.

Bảng trên là mẫu thiết kế. Prototype render, ảnh và tương tác runtime `NOT_RUN`.

### Lời nhắn trên từng quyết định (#638)

Trong sheet Bàn viết và chi tiết mở từ hộp thư, đọc trạng thái → thời điểm → lời nhắn kiểm duyệt riêng tư → hành động hiện có. Thời điểm bản chụp lấy từ `revision.created_at`, giờ quyết định lấy từ `decided_at`; không suy thời điểm gửi duyệt từ thời điểm chụp. Chi tiết mở trực tiếp ghi rõ cả hai khi có quyết định. [Quy ước ngày giờ Product Web](../../design-system/time-formatting.md). “Đang công khai” lấy từ public pointer. Lời nhắn xuống dòng theo chiều rộng sheet. Bản duyệt cũ thiếu message chỉ hiện trạng thái. Bản từ chối thiếu lời nhắn ghi “Không có lời nhắn.” (R1). Focus, Back và lịch sử dùng cùng sheet hiện hành.

### Delta dialog gọn R1 (#477, 03/12/2026)

Theo phản hồi bố cục thiếu đối xứng, dài và nhiều chữ: một khối kết luận duy nhất trên nền
`surface-container-low`, không tiêu đề phụ hay card lồng; lời nhắn có tiền tố chỉ dành cho trình
đọc màn hình. Dòng phụ “Bản N · giờ”, quyết định đã bị thay thế thêm “Quyết định cũ”. Desktop là
dialog 456 px, hai nút bằng nhau; dưới 760 px là bottom sheet, nút xếp dọc full width, nút chính dưới.
Nhãn ngắn: Từ chối / Đã duyệt / Chờ duyệt / Giữ nguyên; trạng thái khác giữ nhãn hiện hành.
“Xem xét lại” chỉ mở ô lý do tùy chọn và focus vào đó; “Gửi” mới tạo POST; “Hủy” đóng ô, giữ chữ
trong phiên và trả focus. Không hiện số quyết định, không lặp lại lý do tác giả sau khi gửi; lý do
kết luận vẫn hiện. Lịch sử là danh sách phẳng “Bản N · nhãn · giờ”, thu gọn mặc định, mở bằng nút
có `aria-expanded`; mục công khai có thẻ “Công khai”. Trang exact từ Thông báo dùng cùng khung:
`Sửa bài` (khi cần xử lý), `Xem xét lại`, `Lịch sử` xếp dọc. Thiết kế:
[Drive R1](https://drive.google.com/drive/folders/12CeFrk3wVQGYBMetdCQIbixoERPRkCDU),
[canvas](https://claude.ai/artifact/5bTbHpTbz2aN3q2HZWqPKD). Dark theme chưa có bản vẽ riêng; dùng token hiện hành.

### Delta dialog và lịch sử #706 (30/11/2026)

Header dùng UI sans và nút đóng cùng hàng; trạng thái, tên, metadata, lời nhắn thật và hành động theo quyền server giữ thứ tự. Lịch sử thu gọn mặc định, chỉ xuất hiện khi phép chiếu còn quyết định, trạng thái gửi duyệt hoặc hồ sơ có ý nghĩa; nhóm theo revision, mới trước, loại đúng revision/decision đang xem và snapshot chưa gửi không có hồ sơ. Đích exact cũ không đổi; pointer công khai và lời nhắn lấy từ snapshot server. Tình trạng browser, keyboard và so sánh ảnh sau sửa cần xác nhận bằng evidence của #706.
