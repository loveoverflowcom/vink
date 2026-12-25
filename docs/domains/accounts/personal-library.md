# Tài khoản · Đọc gần đây, Đã lưu và Cài đặt

[Epic #1117](https://github.com/loveoverflowcom/vink/issues/1117) · Product Web · LayoutSpec R4, 25/12/2026

Người đọc muốn mở tiếp một bài vừa xem hoặc tìm bài đã chủ động lưu. Trên Tài khoản,
hai việc này đứng trước các tùy chọn ít dùng. Người đọc vẫn có thể mở Cài đặt từ đầu trang.

| Chiều | Phạm vi |
| --- | --- |
| Sản phẩm | Chủ sản phẩm chọn lưu 16 bài gần đây đồng bộ theo tài khoản, chưa có nút xóa lịch sử, Đã lưu có mục riêng, bỏ tab hồ sơ nhưng giữ liên kết cũ, mở Cài đặt riêng. Xem [ACC-04](README.md#acc-04), [ACC-05](README.md#acc-05) và [SAV-02](../saved-works/README.md#sav-02). |
| Quyết định và kiến trúc | [VDR-PERSONAL-LIBRARY@r2](../../decisions/proposals/account/VDR-PERSONAL-LIBRARY.r2.toml) và [VDR-SAVED-WORKS@r2](../../decisions/proposals/saved-works/VDR-SAVED-WORKS.r2.toml) là đề xuất `PENDING`. Thời điểm ghi, cách trình bày, số dòng xem trước và cách lưu dưới đây là đề xuất triển khai. |
| Triển khai | [Reader và Tài khoản](../../../apps/vink-web/src/pages/saved_profile.rs) dùng [hợp đồng riêng](../../../services/vink-app/contracts/http/v1/saved-works.md#đọc-gần-đây-trong-tài-khoản) và [PostgreSQL](../../../services/vink-app/src/persistence/recent_reads.rs). Từ [#1123](https://github.com/loveoverflowcom/vink/issues/1123) ([đặc tả URL](../../architecture/canonical-urls.md)), Tài khoản chạy ở `/me`, Cài đặt ở `/settings`, Đã lưu ở `/me/saved` (GET/HEAD `/toi`, `/toi?quan-ly=cai-dat`, `/toi?quan-ly=da-luu` chuyển hướng 301 một bước). |
| Kiểm chứng | [Ca PostgreSQL và HTTP](../../../services/vink-app/tests/postgres/saved_works.rs), [hành trình Web](../../../apps/vink-web/e2e/saved-profile-smoke.mjs), [giữ 16 và hiện 15](../../../apps/vink-web/e2e/saved-profile-lifecycle.mjs) và [ghi sau hydrate](../../../apps/vink-web/e2e/reader-ssr-boundary.mjs). Kết quả theo SHA nằm ở [#1119](https://github.com/loveoverflowcom/vink/pull/1119), [#1128](https://github.com/loveoverflowcom/vink/pull/1128) và PR của [#1152](https://github.com/loveoverflowcom/vink/issues/1152) (tiêu đề, trạng thái trống từng mục, tải, lỗi và Thử lại). Ca hai mục cùng trống kiểm tra giao diện sáng và tối ở 360, 390 và 1280 CSS px, thêm 320 px với chữ 200%. |

## LayoutSpec R4

Giữ nhãn **Tài khoản** trong điều hướng hiện có. Màn chính dành cho thành viên đã xác nhận
phiên. Các ID dưới đây chỉ vùng thiết kế. Các màn con dùng
[bộ định tuyến hiện hành](../../../apps/vink-web/src/pages/me.rs).

```text
Screen #account — /me
  Column #main — Tài khoản
    Row #identity — ảnh đại diện, bút danh, @handle khi có địa chỉ
      Link #settings-entry — bánh răng và Cài đặt
    Row #profile-actions — bút và Chỉnh hồ sơ, Xem hồ sơ khi có địa chỉ
    Region #recent — Đọc gần đây (H2)
      List #recent-works — tối đa 15 bài, mỗi thẻ có nhan đề, trích đoạn và tác giả
      State #recent-empty — sách có đồng hồ, “Bạn chưa đọc bài nào gần đây.”
    Region #saved-preview — Đã lưu (H2), Xem tất cả
      List #saved-sample — tối đa 3 dòng đầu theo thứ tự danh sách đầy đủ, dấu trang ở mép phải thẻ đọc được
      State #saved-preview-empty — sổ có dấu trang, “Bạn chưa lưu bài nào.”

Screen #saved — /me/saved (về Tài khoản, Đã lưu)
  List #saved-list — bài mới lưu trước, Bỏ lưu trên từng dòng
  State #saved-empty-heading — sổ có dấu trang, hướng dẫn Lưu và liên kết Khám phá tác phẩm
  Button #more — Xem thêm khi còn trang

Screen #settings — /settings (về Tài khoản, Cài đặt)
  Link #privacy — Quyền riêng tư
  Link #management — Quản lý tài khoản
  Region #appearance — Chế độ màu, Cỡ chữ, Thanh điều hướng
  Region #notifications — Thông báo, công tắc đẩy duy nhất của trình duyệt này (#1152)
  Button #logout — Đăng xuất

Screen #author — /@handle
  Region #profile — ảnh, bút danh, địa chỉ, giới thiệu, số liệu theo quyền
    Link #edit-own — bút và Chỉnh hồ sơ, chỉ dành cho chủ
  Region #works — Tác phẩm công khai
  Region #collections — Tuyển tập công khai
```

- **Nhận diện.** Giữ [quy tắc R5](account-profile-design.md) về ảnh, bút danh và thiết lập
  địa chỉ. Tên gợi ý chưa xác nhận vẫn mở được trang tác giả nên hiện như địa chỉ đã
  xác nhận. Chưa có địa chỉ vẫn chỉnh được hồ sơ và dùng cả hai mục riêng, chỉ ẩn Xem hồ sơ. Lỗi đọc địa chỉ cho thử lại tại chỗ. Hồ sơ giữ avatar thật,
  số theo dõi và Ấn khi được phép. Chỉ đánh dấu Tài khoản trên hồ sơ khi đã xác nhận đúng chủ.
  Đặt biểu tượng quyền xem cạnh nhãn Đang theo dõi. Hai mục Tác phẩm và Tuyển tập
  khi rỗng dùng minh hoạ trang viết và chồng sách. Bỏ cả thanh chọn nếu chỉ còn Tác phẩm.
- **Bố cục.** Trên màn rộng, đặt Chỉnh hồ sơ và Cài đặt bên phải thông tin cá nhân.
  Đọc gần đây xem trước tối đa 15 trong 16 bài, chia trang 2 thẻ khi vùng hẹp hơn 39 rem
  và 3 thẻ từ 39 rem. Khi chỉ có một bài, thẻ rộng hết hàng ở mọi bề rộng, giữ trích đoạn
  với độ đo tối đa 65 ký tự, để không bỏ trống phần còn lại của hàng.
  Thẻ dùng padding 20 px, các dòng cách nhau 8 px. Nhan đề Literata 18 px, tối đa hai dòng
  ở Đọc gần đây. Trích đoạn công khai (`excerpt`, cùng quy tắc với thẻ Khám phá) đứng giữa
  nhan đề và tác giả: Literata 15 px, tối đa hai dòng, màu `on-surface-variant`, giữ ngắt
  dòng của thơ. Đọc gần đây bỏ trích đoạn ở trang 2 thẻ cho thẻ khỏi chật. Bài không có
  chữ hiển thị thì không có dòng này. Không hiện số phút đọc.
  Thẻ Đọc gần đây mở đầu bằng “Đã đọc” và thời gian tương đối màu `primary`, rồi nhan đề,
  trích đoạn, cuối thẻ là bút danh. Thẻ xem trước Đã lưu mở đầu bằng thể loại (`form`, viên
  thuốc tonal `secondary-container`) khi có, rồi nhan đề, trích đoạn với độ đo tối đa 65 ký
  tự, rồi bút danh và thời gian đăng (`published_at`, như Reader) cùng hàng, ngăn bằng dấu
  chấm giữa; không hiện thời điểm lưu. Dấu trang nằm ở mép phải của thẻ, không bám theo
  khối chữ. Màn Đã lưu đầy đủ cũng hiện trích đoạn hai dòng giữa nhan đề và dòng phụ. Ảnh tác giả 24 px; bút danh 14 px chữ sans màu `on-surface`, thời gian 13 px
  màu `on-surface-variant`.
  Rút gọn tên dài bằng dấu ba chấm và giữ tên đầy đủ trong liên kết. Khi cụm hẹp hơn
  11 rem, đưa thời gian xuống ngay dưới bút danh và bỏ dấu ngăn.
  Chỉ khi tràn mới hiện nút Trước và Sau không viền. Bấm nút hoặc vuốt để chuyển trang.
  Không tự chạy, không có Xem tất cả ở Đọc gần đây. Đã lưu là danh sách
  dọc ngay dưới, có lối Xem tất cả khi có bài. Không hiển thị tổng. Mỗi bài đọc được có một liên kết
  chính với tên truy cập đầy đủ. Tách Bỏ lưu khỏi liên kết bài trên màn đầy đủ.
- **Tiêu đề, khoảng cách và trạng thái trống.** Chủ sản phẩm chọn hướng A ngày 25/12/2026:
  phân vùng bằng khoảng trắng và tiêu đề chữ đọc, không thêm khung hay đường kẻ.
  Hai H2 Đọc gần đây và Đã lưu dùng Literata màu `on-surface`, không icon, cỡ tương đối với
  cỡ chữ người đọc chọn: 22 px dưới 760 px và 24 px từ 760 px ở cỡ mặc định, lớn hơn nhan đề
  tác phẩm 18 px trong thẻ. Hai mục cách nhau 32 px dưới 760 px và 48 px từ 760 px, còn tiêu
  đề cách nội dung của nó 12 px, để tiêu đề thuộc rõ về phần bên dưới. Khoảng từ thẻ nhận
  diện tới mục đầu là 24 px và 32 px. Giữ H2, focus trả về, Xem tất cả và nút cuộn.
  Chỉ khi đọc thành công mà rỗng, mục mới hiện một khối căn giữa ngay trên nền trang, không
  có thẻ hay nền riêng: SVG nét 56 px màu `primary` (sách có đồng hồ hoặc sổ có dấu trang)
  ở trên, ẩn với trình đọc màn hình, rồi đúng một câu 18 px (cỡ `section`) màu
  `on-surface-variant` ở dưới. Trạng thái trống không có tiêu đề riêng, không có dòng gợi ý
  và không phải live region, để tránh lặp lại tiêu đề hoặc câu mô tả. Đang tải và lỗi không
  có biểu tượng này. Hướng A thay tiêu đề sans 18/20 px có icon (20/12/2026); khối trống căn
  giữa giữ theo góp ý ngày 18/12/2026, chủ sản phẩm xác nhận lại ngày 25/12/2026.
- **Màn hẹp và chữ lớn.** Cho tên và hàng thao tác xuống dòng, giữ nút Cài đặt dễ thấy.
  Thẻ vừa vùng đọc, cho phép ngắt nhan đề dài. Khi phóng to 200%, chỉ dải thẻ cuộn ngang.
  Thẻ cuối vẫn mở được bằng bàn phím.
  Không dùng lớp phủ mới hoặc đặt thao tác dưới thanh điều hướng cố định.
- **Giao diện.** Sáng và tối dùng cùng thứ tự, token nền, chữ, focus và trạng thái chọn của
  [hệ thiết kế](../../design-system/README.md). Đánh dấu Tài khoản khi ở các màn con.
  Lựa chọn hiện hành trong Cài đặt có dấu chọn và trạng thái truy cập. Giữ
  [Giao diện R1](../../design-system/appearance-preferences.md) theo phiên Active trên thiết bị,
  gồm cỡ chữ 100% và 125%. Không tự đồng bộ tùy chọn này cùng lịch sử.

## Interaction và phục hồi

| Tình huống | Phản hồi và điểm trở về |
| --- | --- |
| Mở Tài khoản | Chờ xác nhận phiên trước khi tải dữ liệu riêng. Khách và tài khoản bị hạn chế giữ luồng xác thực, trợ giúp và xóa tài khoản hiện hành. Không chặn trang vì một trong hai danh sách chậm. |
| Đang tải, rỗng, lỗi | Mỗi mục giữ tiêu đề và vùng tải riêng. Chỉ khi thành công mới hiện biểu tượng trang trí cùng “Bạn chưa đọc bài nào gần đây.” hoặc “Bạn chưa lưu bài nào.” Lỗi có Thử lại trong mục. Làm mới cùng phiên giữ phần đầu trang đã xác nhận. |
| Chọn bài | Chạm, click hoặc Enter mở Reader theo WorkId. Back khôi phục mục, trang, vị trí cuộn và focus theo WorkId sau khi đối soát thứ tự mới. Nếu bài biến mất, về bài kế tiếp hoặc tiêu đề mục. |
| Duyệt bằng bàn phím | H1 cho màn, H2 cho mục, thứ tự Tab theo cây. Enter hoặc Space kích hoạt nút. Tự đưa thẻ đang focus vào vùng thấy được. Có tên truy cập cho nút biểu tượng. Tắt chuyển động cuộn khi người dùng giảm chuyển động. |
| Xem tất cả | Focus tiêu đề Đã lưu. Giữ 20 bài mỗi trang và cursor. Bỏ lưu chờ xác nhận, cập nhật cả hai nơi, chuyển focus hợp lý. Khi mất phản hồi, giữ trạng thái đã biết và đọc lại. Back về Xem tất cả hoặc tiêu đề nếu đã rỗng. |
| Mở Cài đặt | Trang chính không bày các tùy chọn. Cài đặt chứa nhóm Thông báo với công tắc đẩy theo thiết bị khi phiên có phạm vi Thông báo. Vào trang không xin quyền trình duyệt; xem [Web Push](../notifications/web-push.md#lát-web-940). Mở màn con từ đầu, focus tiêu đề. Từ Quyền riêng tư và Quản lý tài khoản quay về đúng hàng trong Cài đặt. Từ Cài đặt quay về nút mở. Giữ các URL quản lý, xóa và quyền riêng tư hiện hành, kể cả khi truy cập trực tiếp. |
| Đổi phiên, đăng xuất hoặc thu hồi quyền | Xóa trạng thái riêng khỏi màn, bỏ phản hồi cũ, kiểm lại phiên khi khôi phục trang từ bộ nhớ trình duyệt. Không để phím Back hiện dữ liệu người trước. Giữ bảo vệ thay đổi chưa lưu khi rời biểu mẫu. |

### Liên kết Đã lưu

Tài khoản và thao tác “Mở Đã lưu” của Reader dẫn thẳng tới danh sách của phiên hiện tại.
Nút quay lại của màn Đã lưu trả về đúng trang đã mở nó. Mở từ trang ngoài Tài khoản
(như “Mở Đã lưu” trên Reader) thì nút mang tên trang đó, ví dụ “Tác phẩm”, và lùi một
bước lịch sử thay vì đẩy thêm Tài khoản. Trang gốc được ghi vào chính mục lịch sử nên
Back/Forward về sau vẫn đúng. Mở từ Tài khoản hoặc mở trực tiếp URL thì vẫn về Tài khoản.
Sửa [lời mời đăng nhập của Reader](../../../apps/vink-web/src/pages/discussion/auth.rs) thành
“Bạn có thể tìm lại bài trong mục Đã lưu của Tài khoản.” Sau đăng nhập, trả focus để người
đọc tự bấm Lưu. Dùng lại [hợp đồng Lưu bài](../../../services/vink-app/contracts/http/v1/saved-works.md).
Áp dụng cùng phép chiếu cho xem trước và danh sách đầy đủ, kể cả dòng trung tính khi
tác giả ẩn hoặc xóa bài. Dòng trung tính nằm chung danh sách đúng thứ tự, không lọc riêng,
và có thiết kế riêng (bản C, chủ sản phẩm duyệt ngày 24/12/2026;
[VDR-SAVED-WORKS@r3](../../decisions/proposals/saved-works/VDR-SAVED-WORKS.r3.toml) `PENDING`):

- Theo yêu cầu thu gọn sau khi xem bản C ngày 24/12, cả hai màn dùng hàng ngang
  có nền như thẻ bài, cùng bề rộng và chiều cao theo nội dung. Ở cỡ chữ mặc định,
  đệm dọc 8 px, biểu tượng tròn 32 px bên trái, cách nhóm chữ căn trái 8 px.
- Theo ảnh hộp thoại ngày 24/12, cả hai màn dùng nút dấu trang đặc “Bỏ lưu”
  48 × 48 px như bài thường, tên truy cập nêu trạng thái. Nền nút trong suốt khi nghỉ,
  chỉ hiện phản hồi theo tương tác thật. Bấm dấu trang bỏ lưu trực tiếp.
  Vùng còn lại là nút riêng mở hộp thoại, kích hoạt bằng Enter hoặc Space.
- Hộp thoại có biểu tượng mắt gạch chéo, tiêu đề theo trạng thái, giải thích bài không còn
  trên Vink hoặc hiện không công khai và hỏi có muốn gỡ khỏi Đã lưu. Chỉ dùng bút danh
  như trên thẻ nếu có. “Đóng”, Escape hoặc bấm ngoài trả focus về thẻ, không gửi lệnh.
  “Bỏ lưu” đóng hộp thoại và gọi cùng thao tác với dấu trang, không chuyển trang.
- Giữ dòng khi chờ máy chủ xác nhận. Sau xác nhận chuyển focus sang dòng kế, rồi dòng
  trước hoặc tiêu đề nếu hết bài. Xem trước đọc lại để bù đủ tối đa ba dòng.
- Dùng chung một mẫu, cùng biểu tượng mắt gạch chéo, chỉ đổi câu “Nội dung đã được ẩn”
  hoặc “Nội dung đã được tác giả xoá”. Mỗi bài giữ một dòng riêng.
- Dòng phụ có ảnh 24 px, bút danh không liên kết, mốc công khai đầu tiên
  dạng `hh:mm, dd/mm/yyyy` theo giờ thiết bị, không kèm nhãn. Khoảng cách với câu trung tính là 8 px ở cỡ chữ mặc định. Tài khoản đã xóa chỉ ghi “Tài khoản đã xóa”, không ảnh hay chữ cái đại diện. Không rõ mốc thì bỏ ngày.
- Khi App cũ chưa trả tác giả, dùng câu “Bạn vẫn đang lưu mục này.” cho cả hai trạng thái.
- Không nhan đề, trích đoạn, thể loại, ngày lưu hay liên kết đọc.

Bài bị gỡ hoặc thiếu không hiện. Giữ thứ tự, phân trang, quyền bỏ lưu và đối soát theo [PRD §18](../../product/requirements.md#18-lưu-bài-để-đọc-lại-saved-works).

Với `/@handle/da-luu`, chờ xác nhận phiên, chủ và handle hiện hành theo quy tắc cũ.
Đúng chủ thì thay mục lịch sử điều hướng bằng màn Đã lưu để Back không lặp. Khách, người
khác hoặc handle không khớp nhận cùng biểu diễn như URL không tồn tại. Không chuyển mọi
URL về danh sách của người đang đăng nhập. HTML công khai, cache dùng chung và nhật ký
không được chứa dữ liệu riêng. Không dựng đầu hồ sơ khi mở danh sách.

## Đề xuất vòng đời Đọc gần đây

1. **Ghi lần mở.** Reader đã hiện thân bài công khai trong tab hoạt động sau khi mở bài
   với phiên thành viên hợp lệ. Tab mở nền chờ tới khi hiển thị. SSR, prefetch, dựng lại
   giao diện, lỗi tải, bản nháp, preview và lần đọc khi còn là khách không tạo bản ghi.
   Không nhập lại lịch sử trước khi tính năng hoạt động.
2. **Giới hạn tại máy chủ.** App lấy chủ từ phiên, kiểm lại quyền và trạng thái công khai
   khi ghi. Chỉ giữ định danh chủ, WorkId và thứ tự lần mở do máy chủ xác lập. Ghi lại cùng
   bài đưa lên đầu. Hợp nhất và cắt còn 16 trong một giao dịch theo chủ, kể cả khi hai thiết
   bị cùng mở. Phân biệt lần mở mới với gửi lại cùng thao tác. Lỗi ghi không cản đọc bài.
3. **Đọc từ thiết bị khác.** Khi vào lại hoặc tải lại Tài khoản, lấy danh sách mới nhất đã
   ghi thành công. Kiểm quyền từng bài, dùng nhan đề và tác giả hiện tại. Bỏ qua bài không
   còn đọc được, không lộ nội dung cũ. Không sao chép nội dung, không đưa lịch sử vào HTML
   công khai, URL, log, AI, đề xuất hoặc xếp hạng. Chưa có nút xóa lịch sử.
4. **Tách dữ liệu.** Không dùng biên nhận, cửa sổ chống trùng hoặc bộ đếm
   [Lượt xem](../work-views/README.md#view-11) để dựng danh sách. Một lần ghi lịch sử không
   tự tăng lượt xem hay lưu bài. Bỏ lưu không xóa lần đọc. Xóa tài khoản thu hồi truy cập
   ngay, chặn ghi muộn, dọn theo [DEL-08](README.md#del-08). Tài khoản đăng ký lại không
   kế thừa lịch sử.

## Kịch bản kiểm chứng

| Phạm vi | Kịch bản cần bằng chứng |
| --- | --- |
| App, API và PostgreSQL | Mở A–P, mở lại A, thêm Q. Đầu danh sách là Q, A, P và không còn B. Đối chiếu trên thiết bị thứ hai. Kiểm tra ghi đồng thời, gửi lặp, thu hồi phiên, bài mất quyền và xóa tài khoản. |
| Web và Reader | Kiểm tra chưa có địa chỉ, URL cũ của chủ và người khác, mở trực tiếp, SSR và hydration, lỗi từng mục, đổi phiên, bỏ lưu mất phản hồi, phân trang rồi Back. Đo request phần hồ sơ, không tải lại thông tin tác giả chỉ để duyệt danh sách riêng. |
| Hình ảnh và thao tác | Chụp cùng dữ liệu ở 360 và 1280 CSS px, sáng và tối. Kiểm tra bố cục ở 100%, cỡ Lớn 125%, phóng to 200%, bàn phím và giảm chuyển động. Đối chiếu ảnh, Ấn, bút và trạng thái chọn. Ghi SHA, kịch bản, kết quả và khoảng trống. |
