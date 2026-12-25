# Ảnh trong tác phẩm · WR-08

Tác giả đặt ảnh vào mạch kể, tiếp tục gõ và mở lại đúng đoạn đã viết. Ảnh đi theo bản
văn mà người xem có quyền đọc. [Yêu cầu WR-08](README.md#wr-08) · [LayoutSpec R2](editor-images-layout.md)
· [Epic #1212](https://github.com/loveoverflowcom/vink/issues/1212).

## Phạm vi và hiệu lực

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | `PRODUCT_DIRECTION_CONFIRMED` ngày 21/12/2026 theo yêu cầu chủ sản phẩm trong phiên giao #1212. Ảnh xen giữa chữ, ưu tiên trải nghiệm viết. Phần đọc ảnh trên CMP làm song song, phần chèn ảnh trên CMP chờ Web nghiệm thu. [VDR-EDITOR-IMAGES@r2](../../decisions/proposals/editor/VDR-EDITOR-IMAGES.r2.toml) `PRODUCT_CONFIRMED` ngày 25/12/2026. |
| Kiến trúc | `ARCHITECTURE_DIRECTION_CONFIRMED` cùng phiên. Crate nội bộ `services/vink-media`, thư mục local trước, đổi kho qua adapter. [VDR-MEDIA-STORAGE@r1](../../decisions/proposals/content/VDR-MEDIA-STORAGE.r1.toml) `PENDING`, chưa có revision hiệu lực. Chi tiết hợp đồng bên dưới là đề xuất. |
| Triển khai | `PARTIAL`, chỉ dùng được ở môi trường thử. App đã có `core` và `persistence-api` cho bước [tiếp nhận ảnh riêng tư](#tiếp-nhận-tại-app-1215) và [gắn vào nháp, đọc riêng](#gắn-vào-nháp-và-đọc-riêng-1216), **mặc định tắt**, dùng [thư viện media](../../../services/vink-media/README.md). [Đối soát và dọn tạm](#đối-soát-và-dọn-tạm-1217) đã có `core`, `persistence-api` và việc nền trong Worker, mặc định chỉ báo cáo. [Chuẩn bị ảnh](#chuẩn-bị-ảnh-tại-trình-duyệt-1218) và [chèn ảnh trong Editor](#chèn-ảnh-trong-editor-1219) đã có `web-ui`, lối thêm ảnh chỉ hiện khi App nhận ảnh. [Khôi phục, bảo vệ rời trang và mở lại nháp có ảnh](#khôi-phục-rời-trang-và-mở-lại-1220) đã có `web-ui`, ảnh đã gắn được đọc lại cả khi App ngừng nhận ảnh mới. [Gửi và xem đúng bản có ảnh](#duyệt-bản-có-ảnh-1221) đã có trong thử nghiệm khi cấu hình kho. Trong thử nghiệm, [Reader](#đọc-ảnh-công-khai-1222) nhận ảnh theo con trỏ công khai sau khi người duyệt kiểm tra đúng bản gửi. [Reader CMP](#đọc-ảnh-trên-android-và-ios-1224) đọc ảnh của bản đang đăng trong thư viện `:shared`, chưa có host sản phẩm. [Chèn ảnh trên CMP](#chèn-ảnh-trên-android-và-ios-1225) chưa bắt đầu vì chưa có trình viết. |
| Kiểm chứng | Bước tiếp nhận kiểm bằng HTTP thật và PostgreSQL scratch trong [`work_images`](../../../services/vink-app/tests/postgres/work_images.rs), bước gắn và đọc trong [`draft_images`](../../../services/vink-app/tests/postgres/draft_images.rs), bước đối soát trên thư mục thật trong [`media_reconcile`](../../../services/vink-app/tests/postgres/media_reconcile.rs). Lệnh và SHA ở PR của [#1215](https://github.com/loveoverflowcom/vink/issues/1215), [#1216](https://github.com/loveoverflowcom/vink/issues/1216) và [#1217](https://github.com/loveoverflowcom/vink/issues/1217). Bước chèn kiểm trên Chrome với App, PostgreSQL và kho thật qua `verify web --scenario editor-chrome` và `--scenario editor-first-draft` ([#1219](https://github.com/loveoverflowcom/vink/issues/1219), [#1220](https://github.com/loveoverflowcom/vink/issues/1220)). Đường đầy đủ từ `/desk/new` tới Reader đã chạy trên Chrome, Safari trong iOS Simulator và Gboard trong Android Emulator. [Nghiệm thu Web](#nghiệm-thu-web-1223) còn thiếu thiết bị thật và trình đọc màn hình. Reader CMP được giao làm trước khi mốc đó đủ. |

Áp dụng cho ảnh tĩnh của tác giả trong bài. Giữ riêng avatar, bìa, ảnh giao diện, nhận xét,
album và nhập ảnh từ URL ngoài. Không mở quyền sử dụng lại ảnh hoặc quyền chuyển thể.
[Định dạng đang ghi](document-format-implementation.md) là Markdown UTF-8. Trong kho,
[VDR-DOCUMENT-SOURCE-FORMAT@r2](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r2.toml)
vẫn `ACCEPTED` và [r4](../../decisions/proposals/content/VDR-DOCUMENT-SOURCE-FORMAT.r4.toml) `PENDING`.

## Ranh giới trách nhiệm

| Thành phần | Trách nhiệm |
| --- | --- |
| [CodeMirror](../../../apps/vink-web/editor/README.md) | Nhận thao tác ở mặt viết tài liệu, theo dõi vị trí, IME và hoàn tác. Worker trình duyệt chuẩn bị ảnh bằng Canvas khi có nhu cầu. |
| [Leptos](../../../apps/vink-web/src/pages/desk.rs) | Giữ phiên, yêu cầu tải, ý định lưu và rời trang. Đối chiếu phản hồi đúng lượt, đúng tác giả và cùng lần mở bài. |
| `vink-media` | Thư viện Rust trong workspace, gọi trực tiếp ở tiến trình sử dụng. Luật nhận tệp độc lập HTTP và SQLx. Module ảnh kiểm tra, chuẩn hóa và cung cấp dữ kiện. Adapter kho thực hiện I/O. |
| [App](../../../services/vink-app/AGENTS.md) | Sở hữu API, chủ bài, hạn mức, schema PostgreSQL, migration, biên nhận, liên kết bản văn, quyền xem, kiểm duyệt và xuất bản. |
| [Worker phía máy chủ](../../../services/vink-worker/src/main.rs) | Chạy đối soát và dọn tạm theo quy tắc của App, dùng kho qua giao diện media. |

Giữ phụ thuộc một chiều. Thư viện media không gọi ngược App, đọc phiên hoặc quyết định ai
được đăng. Phần dùng chung của App giữ luật và giao dịch. Chỉ host cần xử lý ảnh mới kéo codec
vào đồ thị build. Cập nhật kiểm đồ thị và bộ chọn phép kiểm trong xtask khi thêm crate.
Chưa thêm tiến trình, DB, RPC hoặc SDK S3. Xem lại tách codec thành package khi có nơi dùng
độc lập thứ hai. Đo tranh chấp CPU, bộ nhớ và độ trễ lưu chữ để quyết định khi nào tách xử lý.

## Danh tính và dữ liệu

- **Lượt chèn** là một ý định trong Editor. Mỗi ảnh có vị trí và mã lượt riêng, kể cả khi
  dán cùng lúc. Lượt chưa hoàn thành chỉ tồn tại trong phiên.
- **Ảnh** (`AssetId`) chỉ một nội dung bất biến, do App cấp cho đúng tác phẩm. PostgreSQL
  lưu liên kết chủ thể và tác phẩm, trạng thái xử lý, kho và khóa vật lý, kiểu ảnh,
  số byte, hai chiều dương, digest của đầu ra và thời điểm cần đối soát. Thay nội dung
  tạo ID mới. Không dùng tên tệp hay mã băm làm bằng chứng sở hữu.
- **Vị trí sử dụng** là nút ảnh trong [CommonMark](../../../packages/markdown-text/src/lib.rs).
  Cú pháp `![Bến sông lúc sớm](vink-media:019b8000-0000-7000-8000-000000000001)`, luật đọc ở
  [phần gắn vào nháp](#gắn-vào-nháp-và-đọc-riêng-1216).
  Mô tả thuộc từng vị trí, cho phép dùng lại cùng ảnh trong bài. Đọc lại nút ảnh theo
  ngữ pháp đã kiểm thử, bỏ qua ví dụ trong mã và ký tự đã escape. Không lưu AST, chuỗi chờ,
  đường dẫn, dữ liệu base64, URL tạm hoặc URL nhà cung cấp vào nguồn.
- **Liên kết** là tập ảnh App đã xác nhận cho đúng phiên bản. Chỉ dựng ảnh khi có cả nút
  và liên kết. Giữ chữ mô tả cho URL ngoài, bản cũ chưa có liên kết và client cũ. Không
  quét lại lịch sử để tự kích hoạt hình. Khi lưu mới, báo lỗi nếu tham chiếu nội bộ mới
  không hợp lệ, giữ buffer để tác giả sửa. Giữ luật [tên và chữ của nháp](../../../packages/markdown-text/src/name.rs)
  và [nội dung gửi duyệt](../../../packages/markdown-text/src/submission.rs).

## Từ lượt dán đến bản đã lưu

1. **Đợi nháp.** `/desk/new` có ID cục bộ ở phiên bản 0. Giữ ảnh tại máy đến khi App
   xác nhận bản 1 có chữ của đúng tác giả. Hủy trước đó không tạo nháp hoặc tải ảnh.
2. **Tiếp nhận.** Gửi từng ảnh riêng khỏi yêu cầu lưu chữ. Kiểm phiên Product, Origin,
   tư cách, chủ nháp, vòng đời, hạn mức và giữ chỗ trước khi nhận dữ liệu lớn. Áp trần
   cả khi không khai báo chiều dài. Ràng buộc khóa lệnh với chủ thể, bài và dữ liệu.
   Cùng yêu cầu nhận lại đúng kết quả sau mất phản hồi. Tái sử dụng khóa với dữ liệu khác
   phải bị từ chối. Giới hạn lượt đồng thời và tính quota cả phần đang giữ chỗ.
3. **Xử lý.** Ghi nhận lượt đang chờ rồi xử lý và ghi tệp ngoài giao dịch dài. Chỉ chuyển
   sang sẵn sàng sau khi ghi xong và kiểm lại quyền, vòng đời và lượt còn hợp lệ khi commit.
   Mất quyền hoặc lỗi kho không trả thành công. Ghi được tệp nhưng chưa xác nhận trong DB
   phải đối soát được. Hủy tại client không bảo đảm máy chủ chưa ghi.
4. **Gắn vào nháp.** Biên nhận tải trả ID, MIME, chiều rộng, chiều cao và số byte đã xác minh.
   Editor mới chèn Markdown. App kiểm ảnh sẵn sàng thuộc đúng bài và cập nhật tập liên kết
   trong [giao dịch lưu theo phiên bản](../../../services/vink-app/src/persistence/postgres.rs)
   cùng nguồn, tiêu đề và nhãn. Nếu phiên bản cũ hoặc có một ID sai, giữ toàn bộ bản đã lưu.
   Chỉ phản hồi xác nhận nháp chứa ảnh mới kết thúc trạng thái chưa lưu của vị trí đó.
5. **Chụp bản gửi.** Khi [chụp revision](../../../services/vink-app/src/persistence/publication.rs),
   khóa và kiểm lại phiên bản nháp cùng metadata, chụp ID và digest ảnh bất biến trong
   cùng giao dịch. Không sửa nguồn, hàm băm hoặc quyết định lịch sử. Hỏng hay thiếu byte
   không được thay bằng ảnh khác cùng ID. Nếu hỗ trợ [lịch sử sáng tác](writing-history.md)
   sau này, giữ và phục hồi cả liên kết của mốc còn hiệu lực.

Theo [hợp đồng API](../../architecture/protobuf-api-contracts.md), App sở hữu catalog, Protobuf
nghiệp vụ, fixture và mã sinh. Cách truyền byte và các lớp lỗi của bước 2–3 đã chốt ở
[phần tiếp nhận](#tiếp-nhận-tại-app-1215), của bước 4 ở [phần gắn vào nháp](#gắn-vào-nháp-và-đọc-riêng-1216). Không tăng [trần lưu nháp](draft-http-budget.md)
để chứa ảnh. Tên trường của bước 5 là thiết kế đích.

## Chuẩn bị ảnh tại trình duyệt (#1218)

Bước này nằm giữa lượt dán và [tiếp nhận tại App](#tiếp-nhận-tại-app-1215). Web Worker đọc tệp, giới hạn trước khi giải mã, xoay đúng
chiều, thu nhỏ, bỏ metadata rồi trả blob, MIME thật và hai chiều cho Rust điều phối tải lên. Hợp đồng, mã lỗi, cách chạy và
số đo nằm ở [README của Editor](../../../apps/vink-web/editor/README.md#chuẩn-bị-ảnh-1218). Máy chủ vẫn kiểm lại từ đầu.

- Hủy, đổi chủ hoặc rời bài trả `cancelled` và không có blob, nên không có gì để gửi. Các lượt khác chạy tiếp.
- Tệp gốc không bao giờ là kết quả. WebP đã vừa kích thước giữ bitstream trong container mới, không còn EXIF, XMP hay phần nối sau ảnh.
- Ảnh động, SVG và tệp lỗi bị từ chối kèm mã, không lấy khung hình đầu. PNG được kiểm CRC tại đây vì Firefox vẫn vẽ
  tệp PNG hỏng, và lần mã hóa mới sẽ che lỗi đó khỏi máy chủ.
- Trình duyệt bị thử bằng một hình nhỏ trước ảnh đầu tiên. Chế độ riêng tư làm nhiễu canvas bị từ chối, vì hình gửi đi sẽ khác hình tác giả chọn.

**`CHOICE-01`: thiếu OffscreenCanvas thì báo không hỗ trợ tại lượt ảnh, chữ vẫn lưu bình thường.** Không làm đường dự phòng trên luồng chính,
vì hai lý do. Khi gõ trong lúc chuẩn bị bốn ảnh, canvas trên luồng chính đẩy p95 từ 36,5 lên 79,6 ms, và lên 356,7 ms trên máy yếu mô phỏng.
Worker giữ 36,3 và 57,1 ms. Ngoài ra Tailwind v4 mà Web đang dùng yêu cầu [Safari 16.4, Chrome 111, Firefox 128](../../engineering/tailwind-web-foundation.md),
các bản này đều có OffscreenCanvas trong Worker, nên đường dự phòng gần như không có người dùng. Safari 26.5 trong iOS Simulator đạt cùng hợp đồng.
Nó không mã hóa được WebP nên gửi PNG hoặc JPEG đã xử lý. Thiết bị thật còn thiếu ở [nghiệm thu Web](#nghiệm-thu-web-1223).

## Chèn ảnh trong Editor (#1219)

Bước 1 ở trên và phần Editor của bước 4. Dán, thả tại điểm thả hoặc nút **Chèn ảnh**. Hàm và luật từng thao tác nằm ở
[README của Editor](../../../apps/vink-web/editor/README.md#chèn-ảnh-1219).

**Bật thử.** App chỉ ghi `<meta name="vink-work-images" content="enabled">` vào trang khi `VINK_MEDIA_UPLOADS=enabled`. Thiếu
thẻ này thì Bàn viết không có nút, không giữ ảnh dán và không gọi API ảnh. Production và gói tĩnh trên Edge không có thẻ,
nên tác giả không gặp lối vào chưa dùng được. Thẻ chỉ quyết định hiển thị. App vẫn tự chặn bằng `404`.

**Ảnh chờ chỉ nằm trong phiên.** Văn bản không chứa chuỗi tạm, URL `blob:`, base64 hay tên tệp. Tham chiếu được ghi sau khi App
trả ảnh `ready`. Đang gõ dở một từ thì việc ghi đợi tới khi hết từ hoặc hai giây không có phím. Gboard không báo composition trong
Editor. Trước [#1223](https://github.com/loveoverflowcom/vink/issues/1223), ảnh tới giữa từ làm Gboard quên từ đó và “đường” thành “đươngf”.

**Điều kiện gửi.** Bài phải có chữ, bản 1 đã được xác nhận và tác giả còn phiên. Ảnh dán vào bài trống ở lại máy, khung ảnh mời
thêm tiêu đề hoặc vài chữ, không tạo nháp rỗng. Mất phiên hoặc đổi tài khoản thì yêu cầu đang gửi bị hủy và phản hồi cũ mất hiệu lực.

**Một ảnh, một khóa lệnh.** Khóa giữ nguyên qua mất phản hồi, thử lại, hủy rồi hoàn tác. App nhờ đó trả lại đúng ảnh đã lưu, không
lưu hai lần. Chỉ đổi khóa khi chính lệnh giữ chỗ trả `image_upload_closed` hoặc `idempotency_key_reused`. Hai ảnh gửi cùng lúc,
theo giới hạn của App. `503` chờ theo `Retry-After`. Lỗi mạng tự thử thêm hai lần rồi mới hỏi tác giả.

**`CHOICE-01`: mỗi ảnh một neo độc lập, có thứ tự khi trùng vị trí.** So với một neo cho cả lượt dán, bằng mô phỏng 4.000 lượt mỗi
cách: hai luồng gửi, mỗi ảnh 0,4 đến 6 giây, 25% lần gửi đầu lỗi và được thử lại sau 8 đến 11 giây, có gõ xen kẽ.

| | Neo độc lập (đã chọn) | Một neo cho lượt dán |
| --- | ---: | ---: |
| Lượt sai thứ tự | 0 | 0 |
| Ảnh đã có ID mà vẫn phải chờ ảnh khác | 0 | 32,4% |
| Thời gian chờ thêm, p95 | 0 | 9,7 giây |
| Khi ảnh đầu lỗi, thời gian chờ thêm p50 / p95 | 0 | 7,2 / 12,9 giây |

Hai cách đều giữ thứ tự. Neo độc lập cho từng ảnh vào bài ngay, nên ảnh đã xong được tự lưu mà không đợi ảnh đang lỗi. Theo dõi
neo không tốn kém: trong bài 200 nghìn ký tự, một phím mất 187 µs khi không có neo và khi có bốn neo, 206 µs khi có 60 neo.

## Khôi phục, rời trang và mở lại (#1220)

Bước 4 ở trên, phía Bàn viết. Hàm của Editor nằm ở [README](../../../apps/vink-web/editor/README.md#chèn-ảnh-1219), trạng thái lưu
ở [`desk_state`](../../../apps/vink-web/src/desk_state.rs).

**Tải xong chưa phải đã lưu.** Một ảnh còn được tính là chưa lưu khi đang chờ trong phiên, hoặc đã thành chữ mà chưa lượt lưu nào
trả ID của nó trong `image_ids`. Hoàn tác bỏ tham chiếu thì hết tính ảnh đó, kể cả khi không cần gửi lượt lưu mới.
Làm lại đưa tham chiếu về thì vẫn cần xác nhận. Khi chữ đã lưu mà còn tham chiếu chưa được xác nhận, thanh lưu ghi “Ảnh chưa được lưu vào bản nháp.”

**Rời trang.** Điều hướng nội bộ, nút quay lại và tải lại trang đều được giữ. Khi chỉ còn ảnh chưa lưu, hộp thoại nêu số ảnh sẽ mất
và cho **Ở lại viết** hoặc **Bỏ ảnh và rời đi**, không mời lưu vì lưu không giữ được ảnh đó. Khi còn cả chữ, **Lưu và rời đi** lưu chữ
rồi vẫn ở lại nếu còn ảnh. Ảnh chưa gửi không được khôi phục sau khi tải lại trang.

**Gửi duyệt.** Còn ảnh chờ hoặc lỗi thì không gửi, kể cả ảnh dán sau khi bấm gửi mà trước khi bản lưu xong. Phần gửi duyệt nêu
“Còn ảnh chưa lưu.” và nút **Đến ảnh cần xử lý**. Trang chỉ di chuyển khi tác giả bấm.

**Lưu bị từ chối vì ảnh.** `422 image_reference_unusable` không ghi gì. Chữ giữ nguyên, khung tại chỗ tham chiếu nêu tên ảnh theo mô tả
và cho **Bỏ ảnh**. Khi phản hồi không có ID, chỉ đánh dấu địa chỉ sai cú pháp mới thêm so với bản đã lưu.
Tự lưu và Lưu đều đợi tới khi bỏ tham chiếu. Nếu hoàn tác đưa tham chiếu trở lại, cảnh báo hiện lại ngay.

**Mở lại.** Editor và `/desk/:id/read` chỉ dựng ảnh có trong `images` của đúng phiên bản vừa đọc, theo địa chỉ riêng
`GET /api/v1/drafts/{work}/images/{asset}/content`. Tham chiếu khác, ảnh URL ngoài và chữ trong mã vẫn là chữ, không phát yêu cầu nào.
Máy chủ render khung trang, không đưa địa chỉ ảnh riêng vào HTML. Byte không tải được thì giữ mô tả và cho thử lại.

**`CHOICE-01`: ảnh giữ vòng tải riêng, phiên lưu chỉ nhận trạng thái tổng.** So với đưa phần ảnh vào chính lượt lưu:

| | Vòng tải riêng (đã chọn) | Ảnh nằm trong lượt lưu |
| --- | --- | --- |
| Ảnh hai lỗi | Chữ và ảnh khác vẫn tự lưu | Lượt lưu phải chờ hoặc phải tách từng phần |
| Mất phản hồi | Tải và lưu đối soát bằng khóa, phiên bản riêng | Một kết quả chưa rõ che cả hai |
| Phần `LeaveGuard` phải biết | Số ảnh chờ và ID chưa được xác nhận | Toàn bộ hàng đợi tải |

Lý do chính là phép đo ở [#1219](#chèn-ảnh-trong-editor-1219): neo độc lập cho ảnh đã xong được lưu ngay.

## Tiếp nhận tại App (#1215)

Bước 2 và 3 ở trên, chưa gồm gắn vào nháp. Đường ghi trả `404` cho tới khi máy chủ đặt
`VINK_MEDIA_UPLOADS=enabled` cùng `VINK_MEDIA_ROOT` tuyệt đối. Chỉ bật ở môi trường thử. Mở ghi ở
production còn cần bật [dọn tạm](#đối-soát-và-dọn-tạm-1217) với thời gian chờ được chủ sản phẩm duyệt, và đo tải
trên máy đích.
Trường, mã trạng thái và fixture nằm ở [hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/README.md#ảnh-riêng-tư-của-nháp-1215).

1. **Giữ chỗ** bằng lệnh nhỏ (Protobuf hoặc JSON): khóa lệnh, MIME, số byte, SHA-256 của tệp sẽ gửi.
   App kiểm phiên Product, Origin, tư cách, chủ nháp, vòng đời và hạn mức rồi mới ghi hàng
   `work_images` ở trạng thái `pending`, kèm khóa kho do máy chủ sinh. Hàng có trước byte đầu tiên.
2. **Gửi byte thô** vào đúng `asset_id`. App kiểm lại quyền, hạn giữ chỗ, `Content-Type` và chiều dài
   khai báo trước khi đọc. Trong lúc đọc, dừng ngay khi vượt số byte đã giữ chỗ, kể cả body chunked.
   Digest phải khớp lệnh. Chuẩn hóa và ghi kho chạy ngoài giao dịch.
3. **Xác nhận** trong giao dịch ngắn theo thứ tự khóa tác phẩm rồi tư cách tác giả. Kiểm lại quyền,
   nháp, vòng đời, hạn mức và hạn giữ chỗ. Đủ điều kiện mới chuyển `ready` và trả biên nhận.

**Mất phản hồi.** Gửi lại đúng lệnh giữ chỗ trả cùng `asset_id`, và trả biên nhận đầu tiên nếu ảnh đã
sẵn sàng. Đây là cách lấy lại biên nhận mà không gửi lại tệp. Nếu gọi lại `PUT`, App vẫn kiểm MIME,
số byte và digest dưới cùng trần nhận trước khi trả biên nhận cũ, không chạy lại codec hay ghi kho.
Khóa dùng lại với tác phẩm hoặc dữ liệu khác bị từ chối. Chính lệnh cũ có thể gia hạn chỗ đã hết hạn.
Câu lệnh chuyển sang `ready` kiểm hạn lần cuối để thời gian chờ ghi không tạo biên nhận quá hạn.

**Lỗi giữa kho và DB.** Khi kho đã nhận tệp mà bước xác nhận không thành, không có biên nhận. Hàng vẫn
giữ khóa kho, ở `pending` quá hạn hoặc `failed` (kho có byte khác dưới cùng khóa). Đó là hai nhóm mà
[bước đối soát](#đối-soát-và-dọn-tạm-1217) xét. Hàng `ready` cũng không tự chứng minh tệp còn trong kho.

| Giới hạn thử (`UploadLimits::TRIAL`) | Giá trị |
| --- | ---: |
| Một ảnh gửi lên | 12 MiB |
| Ảnh trong một tác phẩm, gồm lượt đang giữ | 60 |
| Tổng byte của một tác giả, gồm lượt đang giữ | 256 MiB |
| Lượt đang giữ của một tác giả | 4 |
| Tệp bị từ chối của một tác giả trong một hạn giữ chỗ | 30 |
| Hạn giữ chỗ / thời gian nhận một body | 15 phút / 60 giây |
| Body đang ở bộ nhớ, toàn App / một tác giả | 5 / 2 |

Đây là tham số thử của #1212, chưa phải cam kết sản phẩm. Byte giữ chỗ tính theo tệp khai báo, byte
của ảnh sẵn sàng tính theo đầu ra đã chuẩn hóa. Lượt hết hạn, bị từ chối hoặc `failed` không chiếm hạn mức.

**`CHOICE-01`: tách lệnh Protobuf khỏi luồng byte.** Một message chứa cả ảnh buộc App nhận hết tệp rồi
mới biết khóa, loại và digest, nên không giữ chỗ trước được như [bước 2](#từ-lượt-dán-đến-bản-đã-lưu)
yêu cầu. Tách ra cũng giữ đúng một bản byte trong bộ nhớ. Đo heap đỉnh ngày 22/12/2026 trên Apple M4,
bản release, body 12 MiB chia khung 64 KiB, mọi lượt đến xen kẽ:

| Cách gửi | 1 lượt | 2 lượt | 5 lượt |
| --- | ---: | ---: | ---: |
| Protobuf `bytes` theo mã sinh hiện tại (`Vec<u8>`) | 24,0 MiB | 48,0 MiB | 120,0 MiB |
| Protobuf `bytes` không sao chép (`Bytes`) | 24,0 MiB | 36,0 MiB | 72,0 MiB |
| Byte thô có giới hạn, băm khi nhận (đã chọn) | 12,1 MiB | 24,1 MiB | 60,1 MiB |

Số đo chỉ gồm bước nhận và giải mã, chưa gồm codec ảnh. Đổi lại là hai lượt gọi cho mỗi ảnh và một
ngoại lệ có tên (`raw_request_types`) trong [catalog API](../../architecture/protobuf-api-contracts.md).

**Riêng tư.** Biên nhận chỉ có ID, MIME, hai chiều và số byte của ảnh đã chuẩn hóa. Khóa kho, đường dẫn,
digest và URL không rời App. Khi kho lỗi, log chỉ ghi loại lỗi. Không ghi khóa kho, đường dẫn, chi tiết
do kho trả về, byte, tên tệp hoặc chữ của nháp. Lệnh không có trường tên tệp.

**Các lựa chọn kỹ thuật của #1215**

- **CHOICE-02** giữ kết quả `rejected` để trả lại đúng lỗi khi mất phản hồi. Không tính hàng này vào
  quota ảnh vì không có tệp hợp lệ. [#1217](https://github.com/loveoverflowcom/vink/issues/1217) chặn số hàng
  tăng nhanh bằng trần 30 tệp bị từ chối trong 15 phút (`503 image_upload_busy` cho lệnh mới, lệnh cũ vẫn
  nhận lại đúng lỗi) và [dọn biên nhận](#đối-soát-và-dọn-tạm-1217) sau thời gian chờ.
- **CHOICE-03** dùng chung `409 image_upload_closed`. Sau lỗi này ở `PUT`, gửi lại lệnh giữ chỗ cũ.
  Nếu lệnh đó cũng trả mã này, khóa cũ cần đối soát và client dùng khóa mới. Như vậy client xác định
  được bước tiếp theo mà không cần biết tình trạng nội bộ của kho.
- **CHOICE-04** giữ các tham số thử trong bảng. Trần một ảnh khớp codec, năm body khớp một luồng xử lý
  và bốn chỗ đợi, hai body mỗi tác giả để còn chỗ cho người khác. Khi mất kết nối, chỗ vẫn được giữ
  tới khi codec hoặc kho nhả dữ liệu. Số đo trên chỉ áp dụng cho bước nhận. Cần đo tải và bộ nhớ
  trên máy đích trước khi điều chỉnh các ngưỡng hoặc mở ghi thật.

## Gắn vào nháp và đọc riêng (#1216)

Bước 4 ở trên, cùng chốt chặn ở bước 5 khi chưa có đường duyệt ảnh. Trường và fixture nằm ở
[hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/README.md#ảnh-gắn-vào-nháp-1216).

**Cú pháp.** Chỉ một nút ảnh CommonMark có đích đúng bằng `vink-media:` cộng UUID chữ thường, đủ gạch nối
mới là tham chiếu. Ảnh kiểu tham chiếu (`![ben]`) cũng là nút ảnh. Mã trong dòng, khối mã, ký tự đã escape,
HTML thô và liên kết thường không phải. Đích dùng lược đồ này nhưng viết khác (viết hoa, thiếu gạch, kèm
tham số, chuỗi chờ) là tham chiếu hỏng. Mọi đích khác là ảnh ngoài, giữ chữ mô tả như trước. Bộ
[mẫu đúng và sai](../../../packages/markdown-text/fixtures/media-references.json) là hợp đồng cho Editor
và Reader sau này. Nguồn, chữ của nháp, hàm băm và revision cũ giữ nguyên.

**Lưu.** App đọc tập ảnh từ nguồn mới rồi ghi nguồn, phiên bản và liên kết trong một giao dịch.

- Chỉ gắn ảnh `ready` của đúng tác phẩm và đúng tác giả. Tham chiếu **mới thêm** mà không gắn được làm cả
  lượt lưu trả `422 image_reference_unusable`, bản đã lưu không đổi. Mã giả, ảnh đang tải, ảnh bị từ chối
  và ảnh của bài khác nhận cùng một câu trả lời.
- Tham chiếu **đã có sẵn** trong bản đang lưu mà chưa có liên kết (bản cũ, App đời trước) không chặn việc
  sửa chữ. Nó vẫn là chữ mô tả, không có ảnh.
- Phiên bản cũ trả `409` và người khác nhận `404` trước khi xét ảnh, nên không lộ gì về ảnh được nhắc.
- Tạo nháp có nhắc ảnh luôn bị từ chối, vì ảnh chỉ tải được vào nháp đã lưu.
- Ảnh và mô tả ảnh không được tính là chữ. Bài chỉ có ảnh không lưu được.
- Bỏ hết vị trí của một ảnh rồi lưu thì liên kết mất. Hoàn tác rồi lưu lại thì gắn lại.

**Đọc.** `GET` cùng địa chỉ đã gửi byte. Mỗi lượt kiểm phiên, chủ nháp, vòng đời và liên kết của phiên bản
hiện tại trước khi so `If-None-Match`, trước khi mở tệp. Ảnh đã tải mà chưa gắn cũng trả `404`. Byte được
so lại với digest đã ghi. Tệp mất hoặc khác trả `500`, kho không trả lời trả `503`, không thay bằng ảnh khác.
Phản hồi mang `private, no-store`, `nosniff` và `Cross-Origin-Resource-Policy: same-origin`. `ETag` là ID ảnh,
không phải digest. `VINK_MEDIA_ROOT` mở đường đọc. `VINK_MEDIA_UPLOADS` chỉ mở thêm việc nhận ảnh mới,
nên có thể ngừng nhận mà tác giả vẫn đọc ảnh cũ.

**Gửi duyệt.** Xem [duyệt bản có ảnh](#duyệt-bản-có-ảnh-1221). Khi chưa cấu hình kho, chụp và gửi bản có ảnh
vẫn trả `422 images_not_reviewable`.

**Khóa.** Lượt lưu khóa tư cách tác giả, hàng ảnh (`FOR SHARE`) rồi tới nháp.
[Bước dọn](#đối-soát-và-dọn-tạm-1217) khóa hàng ảnh trước khi đọc liên kết. Khóa ngoại không cho xóa ảnh đang gắn hoặc gắn ảnh của bài khác.

**`CHOICE-01`: một hàng cho mỗi ảnh khác nhau của nháp, không theo vị trí.** Vị trí, thứ tự và mô tả đã nằm
trong nguồn. Ghi lại chúng là giữ hai bản của một sự thật, và mỗi lần gõ ở đầu bài phải sửa mọi hàng phía
sau. Quyền đọc và việc dọn chỉ hỏi ảnh có được dùng hay không. Đo ngày 22/12/2026 trên PostgreSQL 17.11,
Apple M4, 300 lượt lưu mỗi ca, lấy trung vị ba lần, WAL gồm cả lượt ghi nguồn:

| Vị trí / ảnh khác nhau | Cách lưu | Hàng liên kết ghi mỗi lần gõ đầu bài | WAL mỗi lần gõ đầu bài | WAL mỗi lần gõ cuối bài |
| --- | --- | ---: | ---: | ---: |
| 3 / 3 | Tập ảnh (đã chọn) | 0 | 334 byte | 334 byte |
| 3 / 3 | Theo vị trí | 3 | 747 byte | 517 byte |
| 60 / 20 | Tập ảnh (đã chọn) | 0 | 335 byte | 335 byte |
| 60 / 20 | Theo vị trí | 60 | ≈ 8.550 byte | ≈ 3.740 byte |
| 60 / 60 | Tập ảnh (đã chọn) | 0 | 337 byte | 336 byte |
| 60 / 60 | Theo vị trí | 60 | ≈ 8.600 byte | ≈ 3.730 byte |

Đổi lại, muốn biết ảnh nằm ở đâu phải đọc nguồn. Editor và Reader vốn đã đọc nguồn để dựng bài.

## Đối soát và dọn tạm (#1217)

Worker so từng hàng `work_images` với kho mỗi 15 phút khi có `VINK_MEDIA_ROOT`. Luật nằm ở
[`image_reclaim`](../../../services/vink-app/src/domain/image_reclaim.rs) của App, Worker giữ vòng chạy và kho.
Một lượt gồm hai nửa. **Lập kế hoạch** chỉ đọc và phân loại. **Thực hiện** xóa đúng những gì kế hoạch nêu,
kiểm lại từng ảnh trước khi xóa. Chạy thử là chỉ chạy nửa đầu.

| Biến | Mặc định | Ý nghĩa |
| --- | --- | --- |
| `VINK_WORKER_MEDIA` | `report` | `report` chỉ báo cáo, `reclaim` được dọn, `disabled` tắt việc này. |
| `VINK_WORKER_MEDIA_TEMPORARY_HOURS` | không có | Số giờ dữ liệu tạm phải chờ (1–8.760). Chưa đặt thì `reclaim` cũng chỉ báo cáo dữ liệu tạm. |

Chưa có con số nào được duyệt làm thời hạn sản phẩm. Người vận hành đặt giá trị là áp dụng có chủ ý.

| Tình huống | Nhận ra bằng | Xử lý |
| --- | --- | --- |
| Tệp tạm trong `.staging/` | Tuổi tệp, vì không có hàng nào nói thay | Chưa đủ 1 giờ thì không báo. Dọn sau thời gian chờ. |
| Lượt chưa xong: chưa gửi, hoặc kho đã ghi mà mất phản hồi | `pending` quá hạn hoặc `failed`, rồi hỏi kho | Báo riêng số lượt đã có tệp. Dọn sau thời gian chờ. Lượt còn hạn thì giữ. |
| Ảnh không còn dùng | `ready`, không có liên kết, không bản nào của bài nhắc tới | Dọn sau thời gian chờ, tính từ lần lưu nháp gần nhất. |
| Ảnh rời nháp nhưng bản đã gửi còn nhắc | Đọc nguồn của nháp và mọi revision | Giữ. |
| Ảnh của bài đã xóa hoặc bị gỡ | Vòng đời của tác phẩm | Theo [O-08@r2](../../decisions/proposals/publication/O-08.r2.toml): bài tác giả xóa thì dọn, chậm nhất 30 ngày. Chưa có job dọn nên hiện vẫn giữ. Bài bị thu hồi xuất bản không phải bài đã xóa. |
| Ảnh của tài khoản đã xóa | Việc xóa tài khoản đã xóa chữ xong | Dọn sau 1 giờ, không cần đặt thời gian chờ, theo [DEL-04](../accounts/account-deletion.md). |
| Biên nhận: tệp bị từ chối, ảnh đã dọn | `rejected`, `purged` | Xóa hàng sau thời gian chờ. |
| Thiếu tệp, tệp khác nội dung | Kho trả lời rõ là không có, hoặc khác kích thước hay digest | Báo lỗi, `media-audit` nêu ID từng ảnh. Không sửa, không xóa hàng. |
| Kho không trả lời | Mọi lỗi đọc khác | Đếm riêng. Không coi là thiếu, không dọn ảnh đó. |

Một giờ là sàn kỹ thuật: lâu hơn mọi lượt ghi còn có thể tới kho (60 giây nhận, 10 giây codec, một lần ghi).
Nếu trong một lượt có ảnh đã ghi nhận mà không tìm thấy tệp nào, Worker coi là nhầm volume và không xóa gì.

**Thứ tự dọn một ảnh**

1. Khóa hàng ảnh (`FOR UPDATE SKIP LOCKED`), đọc lại liên kết, nguồn và quyền trong ảnh chụp mới, quyết định
   lại rồi ghi `purging`. Từ lúc này ảnh không gắn, không đọc được và không chiếm hạn mức. Ai đang lưu thì
   Worker bỏ qua ngay, không chờ.
2. Xóa tệp. Xóa lại nhiều lần cho cùng kết quả.
3. Ghi `purged`. Hàng còn lại làm biên nhận để lệnh cũ nhận `409 image_upload_closed`.
4. Sau thời gian chờ, xóa tệp dưới khóa đó thêm một lần để bắt lượt ghi đến rất muộn, rồi xóa hàng.

Dừng ở bất kỳ bước nào thì lượt sau, hoặc Worker khác, làm tiếp từ trạng thái trong DB. Hạn mức được tính
từ các hàng `ready` và `pending`, không có bộ đếm riêng, nên không thể trừ hai lần. PostgreSQL chặn mọi
bước tắt, gồm cả dọn ảnh đang gắn.

**Khóa.** Ai thêm một nơi dùng ảnh phải giữ hàng ảnh tối thiểu `FOR SHARE` cho tới khi commit. Lượt lưu nháp
và lượt chụp bản gửi đều giữ khóa này. Kiểm cả liên kết `revision_images` và nguồn cũ chưa có liên kết.

**Kiểm toàn bộ.** `vink-worker media-audit` đọc mọi hàng và mọi tệp, so digest, in JSON rồi thoát: `0` khi mọi
ảnh nguyên vẹn, `1` khi có ảnh thiếu hoặc hỏng, `2` khi không kết luận được. Lệnh không ghi gì và chạy được
khi [hàng rào khôi phục](../publication/implementation.md#hàng-rào-khôi-phục) đang đóng. Tệp không có hàng nào nhắc tới chỉ được đếm. Cách
dùng khi mount sai, đầy đĩa và sau restore nằm ở [hướng dẫn vận hành](../../../services/vink-media/README.md#hướng-dẫn-vận-hành-trên-vps-vink_media_root).

Log và báo cáo chỉ có số đếm, dung lượng và ID ảnh, không có khóa kho, đường dẫn, digest hay chữ.

**Ranh giới.** Việc này không đặt thời hạn xóa tác phẩm, không coi [lịch sử sáng tác](writing-history.md) đã
chạy. Khi lịch sử có mốc giữ ảnh, mốc phải là một nơi dùng theo hợp đồng khóa ở trên.

**`CHOICE-01`: quét có giới hạn trên chính bảng ảnh, không có hàng đợi riêng.** Tìm tệp thiếu
buộc phải hỏi kho cho **mọi** ảnh `ready`, nên hàng đợi có lease không bỏ được lượt quét. Nó chỉ thêm một nơi
giữ trạng thái phải khớp với bảng ảnh, và một lượt ghi vào đường lưu nháp. Trạng thái `purging` đã đủ để làm
tiếp sau khi dừng, khóa hàng đã đủ để hai Worker không tranh nhau. Đo ngày 22/12/2026 trên PostgreSQL 17.11,
Linux x86-64, 100.000 ảnh của 5.000 nháp và 500 tác giả, 6 KB chữ mỗi nháp, dữ liệu đã nằm trong bộ nhớ:

| Phép đo | Kết quả |
| --- | ---: |
| Một trang 200 hàng, trung vị / chậm nhất | 1,95 ms / 12,5 ms, ≈ 870 buffer |
| Đọc hết bảng theo trang (98.000 hàng) | 956 ms |
| Tìm ứng viên của cả bảng trong một câu, không giới hạn | 130 ms, đọc 100.000 hàng ảnh và 90.000 liên kết |
| Tìm chữ nhắc tới một ảnh không dùng (nháp, chưa có revision) | 0,5 ms |
| Một lượt của Worker: 5.000 hàng, hỏi kho 4.692 tệp trên tmpfs (bản debug, chưa đo ổ VPS) | ≈ 0,6 giây |
| WAL để dọn một ảnh, không / có hàng đợi | 1.111 / 1.453 byte |

Câu tìm ứng viên nhanh hơn nhưng không thấy tệp thiếu, và số hàng nó đọc tăng theo cả bảng. Mỗi lượt đọc tối
đa 5.000 hàng rồi lượt sau đi tiếp, nên 100.000 ảnh cần khoảng 5 giờ để xem hết một vòng. Khi số ảnh làm vòng
này quá dài, tăng số hàng mỗi lượt trước khi nghĩ tới hàng đợi. Hai Worker cùng kế hoạch được kiểm trong
`media_reconcile`: mỗi ảnh chỉ được đếm một lần và người thua không chờ khóa.

## Duyệt bản có ảnh (#1221)

Trong thử nghiệm có `VINK_MEDIA_ROOT`, App kiểm phiên bản nháp và metadata rồi khóa các liên kết cùng ảnh
`ready` của tác giả và tác phẩm. Tập ID phải khớp chính xác nguồn. Mỗi ID khác nhau tạo một hàng
`revision_images` cùng SHA-256 của byte đã chuẩn hóa trong giao dịch chụp revision, metadata và biên nhận.
Lệnh lặp trả biên nhận cũ. Markdown giữ vị trí và mô tả. Không sửa cách băm chữ, ghi bù hay cấp quyền mới cho
lịch sử. Chỉ gỡ liên kết khi xóa tài khoản đã che nội dung revision trong cùng giao dịch.

**CHOICE-01.** Đọc từng ảnh theo ca hoặc hồ sơ phản đối và ID ảnh. Màn tác giả dùng tác phẩm và bản đã gửi.
Mỗi lượt thử lại kiểm riêng phiên và quyền trên đúng đối tượng trước và sau khi đọc kho, so digest,
trả `private, no-store`. Đổi lại có thêm lần đọc DB, nhưng mỗi URL tự xác định nơi kiểm quyền và mất hiệu lực
khi ca đóng hoặc quyền bị rút. Không cấp đường chung theo revision cho người duyệt.
Xem [quyền ca và phản đối](../moderation/staff-router.md) cùng [quyền tác giả](../publication/submitted-revision.md).

Bản gửi thiếu liên kết hoặc tham chiếu hỏng trả `422 images_not_reviewable`. Bản có ảnh hợp lệ chuyển thẳng
đến người duyệt. Có thể từ chối, xử lý phản đối và rút bài. Xem [điều kiện duyệt cho đăng](../moderation/implementation.md).

## Đọc ảnh công khai (#1222)

Trong thử nghiệm có kho riêng, App lấy trường tùy chọn `images` của `/reader` và `/publication`
từ cùng giao dịch đọc con trỏ và nội dung. Mỗi ID chỉ có một bộ kích thước dù tác giả dùng nhiều lần.
Không có liên kết thì giữ nguyên phản hồi cũ. Markdown vẫn chứa văn bản, mô tả và thứ tự từng vị trí.
Chọn gửi cùng phản hồi để SSR có tỷ lệ ngay, tránh một lượt mạng và tránh ghép hai bản khác nhau.
Cả JSON và Protobuf tính ETag theo dữ liệu thực gửi. Xem [fixture](../../../services/vink-app/contracts/http/v1/fixtures/reader.images.json).

Mỗi GET hoặc HEAD tới `/api/v1/works/{work_id}/reader/{revision_id}/images/{asset_id}/content`
đòi đúng con trỏ đọc được và liên kết khớp digest. App kiểm trước khi xét validator, sau khi đọc kho
và đối chiếu byte. Quyền mất trả 404 kể cả với ETag cũ. Lỗi kho khi còn quyền trả 503. Mọi phản hồi ảnh
đều `private, no-store`, Worker bỏ qua cache và trả `no-store`. Tắt nhận ảnh mới vẫn đọc được bản đã lưu.

[Reader Web](../../../apps/vink-web/src/pages/reader_images.rs) chỉ ghép các nút ảnh của
[Markdown](../../../packages/ui-system/patterns/leptos/src/markdown.rs) với danh sách của đúng bản.
Đổi con trỏ bỏ ảnh cũ ngay cả khi người đọc chưa chọn cập nhật chữ. Trở lại tab sẽ lấy lại ảnh.
Khi tải lỗi, kiểm HEAD để phân biệt mất quyền với mất mạng. Khi mất quyền, bỏ khung và kiểm lại trang.
Tab khách không nhận xác nhận thay đổi của tác giả và theo [nhịp READ-02](../public-reading/read-freshness.md#ảnh-của-bản-đăng-1222).
Không hứa xóa bản sao đã tải hoặc thông báo đồng thời cho mọi tab.

## Đọc ảnh trên Android và iOS (#1224)

Thư viện `:shared` của [Reader CMP](../../../apps/vink-mobile/AGENTS.md) dùng cùng trường `images` và cùng URL ảnh với Reader Web.
Wire chỉ có trong `shared.data`. `:core` giữ [model và ticket ảnh](../../../apps/vink-mobile/core/src/commonMain/kotlin/vink/mobile/core/reader/ReaderImages.kt).

- **Chỉ ảnh được cấp.** Dựng ảnh khi nút ảnh Markdown và danh sách của đúng bản cùng nêu một ID. Ảnh chưa `ready`, kiểu lạ hoặc
  kích thước ngoài giới hạn máy thì giữ mô tả trong câu, phần chữ vẫn đọc được. URL trong nguồn không bao giờ thành yêu cầu mạng.
- **Ticket.** Gồm bài, bản, ảnh, thế hệ và lần mount. Runtime kiểm trước khi gửi và sau khi nhận. Đổi bài, A → B → A, bản mới chờ xem,
  gỡ bài, rời màn hoặc tạo lại host đều làm ticket cũ hết hiệu lực và hủy yêu cầu đang chạy.
- **Mất quyền.** `401`, `403`, `404`, `410` của một ảnh bỏ mọi khung và mô tả ảnh của bản đó rồi đọc lại bài một lần. Nếu bài vẫn công khai
  thì chữ ở lại, ảnh không được hỏi lại cho tới khi có nội dung khác. Dòng đang đọc giữ nguyên vị trí.
- **Không lưu.** Byte và điểm ảnh chỉ ở RAM, client HTTP tắt cache. Tải khi khung cách màn hình tối đa một chiều cao, bỏ điểm ảnh khi xa hơn ba.
  Quay lại thì hỏi App lần nữa.
- **Trước khi giải mã.** Nhận tối đa 16 MiB và 4.194.304 điểm ảnh. Đọc khung chứa WebP để từ chối tệp cắt cụt, ảnh động và ảnh khác kích thước đã nêu.
- **Chưa có.** Host sản phẩm [#1062](https://github.com/loveoverflowcom/vink/issues/1062) và [#1063](https://github.com/loveoverflowcom/vink/issues/1063)
  phải gọi làm mới khi app trở lại. Trước đó, bản đang mở chỉ biết mất quyền khi tải một ảnh hoặc khi người đọc làm mới.

`CHOICE-01` chọn adapter riêng từng hệ, không thêm thư viện: Android dùng `ImageDecoder` (API 24–27 dùng `BitmapFactory`), iOS dùng codec Skia
đi kèm Compose. Cả hai giải mã thẳng xuống cỡ khung, mỗi lúc một ảnh, ngoài luồng giao diện. Thư viện ảnh CMP cần tắt kho đĩa mặc định,
thêm dung lượng tải và vẫn phải tự kiểm ticket, nên chưa đổi được gì cho một chỗ dùng.

### Số đo trên máy ảo (24/12/2026)

Host tạm mở `ReaderRoute` thật với máy chủ giả chạy tại máy, bốn ảnh trong một bài. Host và máy chủ không nằm trong repo.
"Giải mã" tính cả bước đưa ảnh sang bộ vẽ. Đây là máy ảo trên máy Mac nên chỉ dùng để so cỡ, không thay máy thật.

| Ảnh | iPhone 17, iOS 26.5 | Android API 37 | Android API 24 |
| --- | --- | --- | --- |
| 1240×1754, trang chữ | 1073×1518, 14–19 ms | 997×1409, 19–53 ms | 796×1125, 21 ms |
| 1920×1920, nền trong | 1110×1110, 18–30 ms | 997×997, 24–43 ms | 997×997, 14 ms |
| 1920×1920 | 1110×1110, 25 ms | chưa ghi số | 997×997, 26 ms |
| 900×4000, ảnh dài | 342×1517, 36 ms | chưa ghi số | 254×1125, 23 ms |
| Bộ nhớ cả app sau khi cuộn hết bài | 78 MB | 107 MB PSS | 70 MB PSS |

Khung hình chậm nhất sau lúc khởi động là 16–34 ms trên iOS và 16–49 ms trên Android 37, 16 ms trên Android 24.
Lúc khởi động là 93–136 ms trên iOS và 83 ms trên Android 37.

| Tình huống | iOS | Android |
| --- | --- | --- |
| Ảnh tới muộn, ảnh lỗi rồi thử lại, chữ 200%, nền tối: dòng đang đọc không nhảy | PASS | PASS (API 37) |
| Rút bài giữa lúc đọc: ảnh kế nhận `404`, app đọc lại và hiện "Nội dung đã được ẩn" | PASS | PASS (API 37) |
| Thay bản giữa lúc đọc: gỡ ảnh cũ, giữ chữ, mời xem bản mới; bản mới hỏi ảnh theo revision mới | `NOT_RUN` | PASS (API 37) |
| Xoay máy: host dựng lại và hỏi App lần nữa | `NOT_RUN` | PASS (API 37) |
| Vùng lưu của app không có ảnh, UUID hay chữ của bài | PASS | PASS (API 37) |
| Máy thật, VoiceOver, TalkBack, mạng di động chậm, ảnh xoay do App xử lý từ tệp gốc | `NOT_RUN` | `NOT_RUN` |

Vì hàng cuối còn `NOT_RUN`, AC-03 của [#1224](https://github.com/loveoverflowcom/vink/issues/1224) vẫn mở.

## Chèn ảnh trên Android và iOS (#1225)

Chưa bắt đầu. Phần này nối ảnh vào trình viết CMP sản phẩm, mà trình viết đó chưa có. [#1225](https://github.com/loveoverflowcom/vink/issues/1225) không cho
dựng màn viết tạm để thay thế, nên ba AC đều mở. Bảng dưới là kết quả kiểm `develop@4401a68e` ngày 24/12/2026.

| Cần có | Đã có | Còn thiếu |
| --- | --- | --- |
| Web và Reader CMP đạt | [Web](#nghiệm-thu-web-1223) đạt 4/5 AC, [Reader CMP](#đọc-ảnh-trên-android-và-ios-1224) đạt 1/3 AC | Máy thật, bộ gõ máy tính và trình đọc màn hình: [#1223](https://github.com/loveoverflowcom/vink/issues/1223), [#1224](https://github.com/loveoverflowcom/vink/issues/1224) |
| App cài được | Thư viện `:core`, `:shared` và host chẩn đoán | App Android [#1062](https://github.com/loveoverflowcom/vink/issues/1062) đang chờ [#1053](https://github.com/loveoverflowcom/vink/issues/1053), rồi tới iOS [#1063](https://github.com/loveoverflowcom/vink/issues/1063) |
| Trình viết lưu theo phiên bản | Ô nhập `VinkTextArea` và [kết luận về bộ gõ](../../design-system/vietnamese-ime.md#ac-03--kết-luận-cho-editor) | Mở nháp, tự lưu, hoàn tác, xử lý xung đột phiên bản. Chưa có issue, chủ sản phẩm giữ phạm vi. Gõ bằng bàn phím thật ở [#1056](https://github.com/loveoverflowcom/vink/issues/1056) |
| Phiên tác giả trên app | App nhận `Authorization: Bearer` ở mọi đường ảnh và nháp | Đăng nhập chỉ trả phiên qua cookie. Cách cấp phiên cho app, nơi cất và luật `Origin` còn mở ở [D-05](../accounts/authentication-authority.md#9-blocker-trước-khi-accepted) |
| Quyền ảnh | Giữ chỗ, gửi byte, gắn vào nháp và đọc riêng dùng được như Web | Không thiếu đường nào. Nhận ảnh vẫn mặc định tắt |

**Phiên Bearer hôm nay.** Đúng tác giả vẫn nhận `403` ở cả ba lệnh ghi (giữ chỗ, gửi byte, lưu nháp) khi yêu cầu thiếu `Origin` của
Product hoặc mang `Origin` khác. Đọc nháp và ảnh không cần `Origin`. Tài khoản khác nhận `404` khi đọc lẫn khi ghi, phiên không được nhận ra thì `401`. Phép kiểm
`a_bearer_session_adds_an_image_only_with_the_product_origin` trong [`draft_images`](../../../services/vink-app/tests/postgres/draft_images.rs)
giữ các điều này trên PostgreSQL thật, với bước Identity xác minh phiên được giả lập. App di động gửi được `Origin` như một header thường, nhưng đó chưa phải quyết định cho client native.

Khi có trình viết, phần ảnh theo các luật đang chạy trên Web, không đặt luật mới. LayoutSpec native lập sau khi Web đạt, gồm bàn phím,
vùng an toàn, focus, hủy bộ chọn, xoay máy và phục hồi.

- **Nguồn ảnh.** Chỉ lấy ảnh khi tác giả bấm chọn hoặc dán. Dùng bộ chọn ảnh của hệ điều hành để không phải xin quyền đọc cả thư viện.
  App chỉ nhận JPEG, PNG và WebP, nên ảnh HEIC của iPhone phải được chuyển trên máy. Bỏ metadata vị trí trước khi gửi.
- **Vị trí và hoàn tác.** Mỗi ảnh một neo và một khóa lệnh, như [#1219](#chèn-ảnh-trong-editor-1219). Hủy bộ chọn không đổi chữ. Không ghi vào bài khi
  bộ gõ còn vùng soạn.
- **Đã lưu.** Theo [#1220](#khôi-phục-rời-trang-và-mở-lại-1220): chỉ báo đã lưu khi App trả ID ảnh trong `image_ids`. Chuyển nền, mất mạng hay mất phản hồi đều chưa phải đã lưu.
- **Đổi phiên.** Mất phiên hoặc đổi tài khoản thì hủy yêu cầu đang gửi và bỏ phản hồi cũ. Không ghi đè nháp của chủ khác.
- **Bị hệ điều hành đóng.** Mở lại từ bản App đã xác nhận. Giữ chữ hoặc ảnh chưa gửi trên máy cần một quyết định riêng.

## Nghiệm thu Web (#1223)

Chưa đủ để coi mốc Web là xong. Luồng chạy trọn trong môi trường thử, nhưng các dòng `NOT_RUN` dưới đây là phép kiểm bắt buộc.
Giao diện khung ảnh theo [LayoutSpec R2](editor-images-layout.md) cũng chưa làm và phần lớn R2 còn chờ duyệt.

| Tình huống | Kiểm ở đâu |
| --- | --- |
| Dán ba ảnh ở `/desk/new` trên mạng chậm, một ảnh lỗi, một ảnh tới giữa lúc gõ, đổi tab, hoàn tác, sửa mô tả, thử lại, lưu, mở lại và đọc riêng | [image-acceptance-smoke.mjs](../../../apps/vink-web/e2e/image-acceptance-smoke.mjs) trong `editor-first-draft`, ở máy bàn và cỡ điện thoại |
| Mất kho thật, hết chỗ thật, tắt nhận ảnh | Cùng file, trong `editor-chrome` |
| Bản B thay bản A trên Reader, URL và ETag cũ, rút bài | Cùng file, trong `publication` |
| Mất phiên, hai chủ, hai tab, mất ACK, đua dọn, đổi bản và thu hồi quyền | PG `work_images`, `draft_images`, `media_reconcile`, `review_images`, `reader_images` |

| Host | Kiểm được | Kết quả |
| --- | --- | --- |
| Chrome trên macOS, rộng 320, 390, 1.280 và 1.440 px, sáng và tối, chữ 100% và 200%, có lượt chỉ cao 420 px | Hành trình đủ ba ảnh, bàn phím, cây trợ năng, không tràn ngang, con trỏ không bị che. Cảm ứng, Telex và VNI là mô phỏng | `PASS` |
| Safari 26.5, iOS Simulator | Hợp đồng chuẩn bị ảnh. Dán ba ảnh, gõ mô phỏng, lưu, mở lại, đọc riêng | `PASS` |
| Chrome 158 và Gboard tiếng Việt, Android Emulator | Gõ Telex bằng từng phím trên bàn phím ảo khi ba ảnh trả lời ngược thứ tự. Con trỏ nằm trên bàn phím | `PASS` sau khi sửa lỗi mất dấu |
| Điện thoại iOS và Android thật, cảm ứng thật | | `NOT_RUN`, chưa có thiết bị |
| Telex của macOS, UniKey trên Windows | | `NOT_RUN` |
| VoiceOver, TalkBack, NVDA | Mới kiểm tên, vai trò và thứ tự trên cây trợ năng | `NOT_RUN` |
| Safari trên macOS, Firefox với toàn hành trình | Firefox mới có hợp đồng chuẩn bị ảnh | `NOT_RUN` |

**Giá khi dán bốn ảnh.** Đo ngày 24/12/2026 trên Apple M4, Chrome 159 headless, bản release, ba lượt mỗi bên, cùng 40 từ gõ bằng composition
mô phỏng. Bốn ảnh dựng nặng 1,5 đến 2,3 MB, qua App và kho thật trên cùng máy.

| | Phím | p50 / p95 / chậm nhất (ms) | Khoảng trống khung hình dài nhất | Tác vụ dài | CPU của trang | Cả bốn ảnh vào bài |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Không có ảnh | 514 | 13,3 / 52,9 / 67,5 | 17 ms | 0 | 1,43 giây | |
| Dán bốn ảnh | 513 | 12,2 / 48,8 / 67,9 | 17 ms | 0 | 2,58 giây | 4,7 giây |

Bài không có ảnh chỉ tải `vink-editor.js` (423 KB trước nén). Ảnh đầu tiên tải thêm Worker 7 KB. Hai lần đo cho bộ nhớ tăng 31 và 57 MiB
so với ngay trước khi dán, nhưng mức nền đó đã gồm phần dựng ảnh mẫu nên số thật có thể cao hơn. [Phép đo riêng bước chuẩn bị](../../../apps/vink-web/editor/README.md#kiểm-và-đo)
ghi 116 MiB. Chất lượng ảnh và chữ cũng nằm ở đó. Chưa đo trên điện thoại hay máy yếu với toàn luồng.

**Tắt nhận ảnh.** Bỏ `VINK_MEDIA_UPLOADS`, giữ `VINK_MEDIA_ROOT` rồi khởi động lại App. Nút **Chèn ảnh** biến mất, API nhận ảnh trả `404`,
dán chữ kèm ảnh vẫn giữ chữ. Ảnh đã lưu vẫn đọc và lưu lại được trong nháp, bản duyệt và Reader. Bỏ cả `VINK_MEDIA_ROOT` thì ảnh cũ
cũng ngừng đọc được. Phục hồi kho theo [runbook](../../../services/vink-media/README.md#5-đối-soát-và-phục-hồi). Khi kho mất tạm thời, App trả `503`,
chữ và liên kết ảnh trong nháp giữ nguyên, có kho lại thì ảnh hiện lại.

**Giới hạn đã biết.** Mỗi tác phẩm có 60 chỗ. Ảnh đã tải nhưng bị bỏ khỏi bài vẫn giữ chỗ tới khi Worker dọn, nên tác giả không tự lấy lại
chỗ ngay được. Dọn mặc định chỉ báo cáo.

## Ảnh hợp lệ và ảnh được phép đăng

Kiểm độc lập tại máy chủ. Thử JPEG, PNG, WebP tĩnh. Phát hiện ảnh động trước bước vẽ
ở client và trước khi chấp nhận tại server. Từ chối SVG, GIF, APNG, WebP động và tệp lỗi.
Giới hạn từng cạnh, số pixel, số khung, bộ nhớ, thời gian và số tác vụ. Kiểm tràn trước
cấp phát lớn. Giải mã đầy đủ bằng định dạng cho phép, xoay đúng chiều, loại metadata riêng,
xác minh đầu ra WebP. Không dựa riêng vào MIME, chữ ký đầu tệp hay kích thước do client gửi.

[Chính sách, giới hạn thử và số đo phía máy chủ](../../../services/vink-media/README.md#chuẩn-hóa-ảnh-tĩnh)
giữ alpha, chuyển màu về sRGB và không nén lại WebP client đã nén.

Web chuẩn bị một ảnh mỗi lần, tối đa 1.920 × 1.920 pixel tính theo diện tích, chất lượng 0,82.
Đây là tham số thử, [số đo sau cả hai bước](#chuẩn-bị-ảnh-tại-trình-duyệt-1218) gồm ảnh chụp, trang chữ dài
và tranh có alpha. Tránh mã hóa mất dữ liệu hai lần khi có thể. Nếu trình duyệt không
xuất được WebP, giữ PNG đã xử lý khi cần bảo toàn độ trong suốt. Không tự gửi bản gốc
chứa dữ liệu vị trí. Giữ [quy ước ảnh nội dung](../../../packages/ui-system/shared/content-images.md)
và phạm vi profile bìa opaque. Với ảnh trong bài, phải kiểm tra được cách xử lý alpha ở
cả hai đầu hoặc nêu rõ loại chưa hỗ trợ trước khi nhận, tránh đổi nền âm thầm.

| Người gọi và đối tượng | Điều kiện cấp quyền, cả khi truy cập URL trực tiếp |
| --- | --- |
| Tác giả, ảnh nháp | Đúng phiên, chủ thể, bài và liên kết còn hiệu lực. Ảnh chưa gắn chỉ được đối soát trong lượt có quyền. Không có đường chia sẻ qua ID. |
| Tác giả, bản đã gửi | Theo [quyền đọc bản đã gửi](../publication/submitted-revision.md), đúng ảnh của bản đó. |
| Người duyệt | [Phiên Staff](../accounts/staff-session.md) của Admin hoặc phiên Product của Moderator theo quyền ca còn hiệu lực. Phản đối chỉ qua Staff. Phải đọc được ảnh trước khi cho phép duyệt. |
| Độc giả | Đúng tác phẩm, đúng revision đang đăng, đủ [điều kiện công khai](../publication/README.md#pub-01) và ảnh thuộc bản đó. Không suy quyền từ trạng thái xử lý tệp. |

Chặn gửi khi chưa có đường duyệt ảnh. Chặn công khai khi Reader chưa bảo đảm quyền.
[Đánh giá chữ](../moderation/implementation.md) không xét được hình. Không gửi ảnh, URL ký
hay dữ liệu nháp cho AI. Không tự duyệt qua kết quả chỉ xét chữ, mock, timeout hoặc lỗi tải.
Quyết định kiểm duyệt, ý định đăng và con trỏ công khai vẫn tách biệt. Bản A đang đăng
vẫn hiện ảnh A trong lúc B chờ. Nếu B bị từ chối hoặc tác giả đã rút ý định thì ảnh B
không thay ảnh A.

Phục vụ qua App, mặc định `private, no-store` trong thử nghiệm. Kiểm quyền trước trả byte,
HEAD nếu hỗ trợ và so khớp ETag. Sau rút quyền, URL công khai cũ không được trả lại nội dung
hoặc 304. Không phát trực tiếp từ thư mục hoặc bucket. Kiểm cả edge, tab cũ, quay lại trang
và callback đến trễ theo [vòng đời đọc](../public-reading/read-freshness.md). Phân biệt
yêu cầu mới với bản sao người dùng đã tải ngoài Vink.

## Kho, dọn tạm và chuyển đổi

- Đề xuất `VINK_MEDIA_ROOT` trỏ đến volume riêng của service, ví dụ `/var/lib/vink-app/media`.
  Khi kiểm thử dùng thư mục tạm. Không ghi vào mã nguồn, tài sản Web, ổ tạm của container
  hay log. Khóa do server sinh. Chặn thoát thư mục và liên kết không kiểm soát.
- `MediaStore` có `put_new` không ghi đè, `read` phân biệt thiếu với không khả dụng và
  `delete` thử lại được. Ghi tệp tạm cùng volume, đồng bộ và công bố nguyên vẹn khi khóa
  còn trống. Kiểm việc khởi động lại, hai lượt cùng khóa và đầy đĩa.
- Phân biệt ảnh chưa từng gắn, ảnh bỏ khỏi nháp và ảnh thuộc bản còn cần giữ. Trước dọn,
  kiểm lại mọi tham chiếu và đánh dấu trong giao dịch loại trừ lần gắn đồng thời. Sau đó
  xóa vật lý có thể thử lại. Khi chưa có hạn dọn được áp dụng, chỉ báo cáo ứng viên.
  Không suy thời hạn xóa tác phẩm từ tệp tạm hoặc WR-07. [O-08@r2](../../decisions/proposals/publication/O-08.r2.toml)
  là quy tắc cho ảnh của tác phẩm đã xóa, chưa triển khai. Chặn quyền đọc ngay khi vòng đời yêu cầu.
- Khi cần Long Vân hoặc Cloudflare R2, kiểm hợp đồng kho trên từng nhà cung cấp. Ghi mới
  vào kho đích, đọc theo vị trí từng ảnh. Chép theo lô, đọc lại so digest và kích thước,
  đổi vị trí có điều kiện nếu đối tượng còn hợp lệ. Quay lui vẫn đọc được tệp sinh ở kho mới.
  Áp dụng thu hồi và xóa cho cả hai kho, kể cả khi phục hồi bản sao lưu.

## Thứ tự và bằng chứng

| Phần | Kết quả cần kiểm |
| --- | --- |
| [01](https://github.com/loveoverflowcom/vink/issues/1213)–[05](https://github.com/loveoverflowcom/vink/issues/1217) | Kho thật, codec, HTTP và PostgreSQL scratch. Đua ghi cùng khóa, sai chủ, mất phản hồi, gắn tranh dọn và phục hồi. |
| [06](https://github.com/loveoverflowcom/vink/issues/1218)–[10](https://github.com/loveoverflowcom/vink/issues/1222) | Chuẩn bị ảnh, Editor, đọc nháp, duyệt và đọc công khai. Kiểm trên host thật, cả đường gọi thẳng và hồi quy bài chỉ có chữ. |
| [11 · Nghiệm thu Web](https://github.com/loveoverflowcom/vink/issues/1223) | Bàn viết tổng hợp bằng chứng App, Worker, Web desktop, trình duyệt điện thoại và Admin theo [R2](editor-images-layout.md). Giữ đường tắt ghi mới độc lập với đọc nội dung đã lưu. |
| [12 · Reader CMP](https://github.com/loveoverflowcom/vink/issues/1224) và [13 · Editor CMP](https://github.com/loveoverflowcom/vink/issues/1225) | Chỉ bắt đầu sau nghiệm thu Web. Kiểm Android và iOS, đọc chéo cùng bản trên Web. Phần 13 chờ [trình viết CMP và phiên tác giả](#chèn-ảnh-trên-android-và-ios-1225). |

Ghi theo từng AC, lệnh, SHA, môi trường, kết quả và giới hạn trong issue. Hồi quy phải
đi qua đúng [ranh giới kiểm chứng](../../engineering/scoped-workflows.md). Bộ kiểm nguồn
và ảnh chụp không thay được kiểm giao dịch, thao tác thật hay quyền đọc từng tệp.
