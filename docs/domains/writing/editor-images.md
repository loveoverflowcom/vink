# Ảnh trong tác phẩm · WR-08

Tác giả đặt ảnh vào mạch kể, tiếp tục gõ và mở lại đúng đoạn đã viết. Ảnh đi theo bản
văn mà người xem có quyền đọc. [Yêu cầu WR-08](README.md#wr-08) · [Tương tác R1](editor-images-layout.md)
· [Epic #1212](https://github.com/loveoverflowcom/vink/issues/1212).

## Phạm vi và hiệu lực

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | `PRODUCT_DIRECTION_CONFIRMED` ngày 21/12/2026 theo yêu cầu chủ sản phẩm trong phiên giao #1212. Ảnh xen giữa chữ, ưu tiên trải nghiệm viết. Hoàn tất toàn bộ Web trước CMP Mobile. [VDR-EDITOR-IMAGES@r1](../../decisions/proposals/editor/VDR-EDITOR-IMAGES.r1.toml) `PENDING`, chưa có revision hiệu lực. |
| Kiến trúc | `ARCHITECTURE_DIRECTION_CONFIRMED` cùng phiên. Crate nội bộ `services/vink-media`, thư mục local trước, đổi kho qua adapter. [VDR-MEDIA-STORAGE@r1](../../decisions/proposals/content/VDR-MEDIA-STORAGE.r1.toml) `PENDING`, chưa có revision hiệu lực. Chi tiết hợp đồng bên dưới là đề xuất. |
| Triển khai | `NOT_IMPLEMENTED` tại [develop@15296fb8](https://github.com/loveoverflowcom/vink/tree/15296fb87c392258391ab86bdbf8ee3efab12c7f). [Web](../../../apps/vink-web/src/document/markdown.rs) hiện mô tả ảnh. [CMP](../../../apps/vink-mobile/AGENTS.md) có thư viện Reader, chưa có trình viết sản phẩm. Kho và bước chuẩn hóa ảnh đã có trong [thư viện media](../../../services/vink-media/README.md), chưa nối App. |
| Kiểm chứng | Đã đối chiếu mã nguồn ở mốc trên. Chưa có kiểm chứng tích hợp WR-08. Tình huống và lệnh cần chạy nằm trong [các phần của epic](https://github.com/loveoverflowcom/vink/issues/1212). |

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
  Đề xuất `![Bến sông lúc sớm](vink-media:019b8000-0000-7000-8000-000000000001)`.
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
nghiệp vụ, fixture và mã sinh. Khi triển khai phải chốt cách truyền byte có giới hạn, phân
biệt lỗi tạm, sai loại, quá lớn, xung đột và mất quyền. Không tăng [trần lưu nháp](draft-http-budget.md)
để chứa ảnh. Mọi tên trường và cú pháp mới trên trang này là thiết kế đích.

## Ảnh hợp lệ và ảnh được phép đăng

Kiểm độc lập tại máy chủ. Thử JPEG, PNG, WebP tĩnh. Phát hiện ảnh động trước bước vẽ
ở client và trước khi chấp nhận tại server. Từ chối SVG, GIF, APNG, WebP động và tệp lỗi.
Giới hạn từng cạnh, số pixel, số khung, bộ nhớ, thời gian và số tác vụ. Kiểm tràn trước
cấp phát lớn. Giải mã đầy đủ bằng định dạng cho phép, xoay đúng chiều, loại metadata riêng,
xác minh đầu ra WebP. Không dựa riêng vào MIME, chữ ký đầu tệp hay kích thước do client gửi.

[Chính sách, giới hạn thử và số đo phía máy chủ](../../../services/vink-media/README.md#chuẩn-hóa-ảnh-tĩnh)
giữ alpha, chuyển màu về sRGB và không nén lại WebP client đã nén.

Đo trên ảnh chụp, ảnh trang chữ dài, tranh và ảnh có alpha. Thử một lượt mỗi lần trên Web,
cạnh dài 1.920 px và chất lượng 0,82 cho ảnh chụp. Đây là tham số thử. Cần đo độ rõ chữ
sau cả hai bước và tránh mã hóa mất dữ liệu hai lần khi có thể. Nếu trình duyệt không
xuất được WebP, giữ PNG đã xử lý khi cần bảo toàn độ trong suốt. Không tự gửi bản gốc
chứa dữ liệu vị trí. Giữ [quy ước ảnh nội dung](../../../packages/ui-system/shared/content-images.md)
và phạm vi profile bìa opaque. Với ảnh trong bài, phải kiểm tra được cách xử lý alpha ở
cả hai đầu hoặc nêu rõ loại chưa hỗ trợ trước khi nhận, tránh đổi nền âm thầm.

| Người gọi và đối tượng | Điều kiện cấp quyền, cả khi truy cập URL trực tiếp |
| --- | --- |
| Tác giả, ảnh nháp | Đúng phiên, chủ thể, bài và liên kết còn hiệu lực. Ảnh chưa gắn chỉ được đối soát trong lượt có quyền. Không có đường chia sẻ qua ID. |
| Tác giả, bản đã gửi | Theo [quyền đọc bản đã gửi](../publication/submitted-revision.md), đúng ảnh của bản đó. |
| Người duyệt | [Phiên Staff](../accounts/staff-session.md), ca và quyền xử lý còn hiệu lực. Phải đọc được ảnh trước khi cho phép duyệt. |
| Độc giả | Đúng tác phẩm, đúng revision đang đăng, đủ [điều kiện công khai](../publication/README.md#pub-01) và ảnh thuộc bản đó. Không suy quyền từ trạng thái xử lý tệp. |

Giữ chặn ở **API gửi và xuất bản** khi chưa có đường duyệt ảnh và đường đọc bảo đảm quyền.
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
  còn `PENDING`, r1 `OPEN`. Chặn quyền đọc ngay khi vòng đời yêu cầu.
- Khi cần Long Vân hoặc Cloudflare R2, kiểm hợp đồng kho trên từng nhà cung cấp. Ghi mới
  vào kho đích, đọc theo vị trí từng ảnh. Chép theo lô, đọc lại so digest và kích thước,
  đổi vị trí có điều kiện nếu đối tượng còn hợp lệ. Quay lui vẫn đọc được tệp sinh ở kho mới.
  Áp dụng thu hồi và xóa cho cả hai kho, kể cả khi phục hồi bản sao lưu.

## Thứ tự và bằng chứng

| Phần | Kết quả cần kiểm |
| --- | --- |
| [01](https://github.com/loveoverflowcom/vink/issues/1213)–[05](https://github.com/loveoverflowcom/vink/issues/1217) | Kho thật, codec, HTTP và PostgreSQL scratch. Đua ghi cùng khóa, sai chủ, mất phản hồi, gắn tranh dọn và phục hồi. |
| [06](https://github.com/loveoverflowcom/vink/issues/1218)–[10](https://github.com/loveoverflowcom/vink/issues/1222) | Chuẩn bị ảnh, Editor, đọc nháp, duyệt và đọc công khai. Kiểm trên host thật, cả đường gọi thẳng và hồi quy bài chỉ có chữ. |
| [11 · Nghiệm thu Web](https://github.com/loveoverflowcom/vink/issues/1223) | Bàn viết tổng hợp bằng chứng App, Worker, Web desktop, trình duyệt điện thoại và Admin theo [R1](editor-images-layout.md). Giữ đường tắt ghi mới độc lập với đọc nội dung đã lưu. |
| [12 · Reader CMP](https://github.com/loveoverflowcom/vink/issues/1224) và [13 · Editor CMP](https://github.com/loveoverflowcom/vink/issues/1225) | Chỉ bắt đầu sau nghiệm thu Web. Kiểm Android và iOS, đọc chéo cùng bản trên Web. Phần 13 còn phụ thuộc trình viết CMP sản phẩm. |

Ghi theo từng AC, lệnh, SHA, môi trường, kết quả và giới hạn trong issue. Hồi quy phải
đi qua đúng [ranh giới kiểm chứng](../../engineering/scoped-workflows.md). Bộ kiểm nguồn
và ảnh chụp không thay được kiểm giao dịch, thao tác thật hay quyền đọc từng tệp.
