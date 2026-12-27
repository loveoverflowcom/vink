# LayoutSpec R8 · Kết quả kiểm duyệt và Bản đã gửi trên Web

Hướng sản phẩm của [Epic #999](https://github.com/loveoverflowcom/vink/issues/999), ghi ngày
10/12/2026 từ `develop@36fa1379b81b1857a435a6ca5d5747e64e8ad81d` trong lát
[#1000](https://github.com/loveoverflowcom/vink/issues/1000). Kế thừa
[LayoutSpec R7](publication-ux-r7.md), [Kiểm duyệt trong Bàn viết](../moderation/desk-moderation-design.md)
và [quy ước ngày giờ](../../design-system/time-formatting.md). Luật đọc nội dung bản đã gửi thuộc
[PUB-SUBMITTED-READ-01](submitted-revision.md).

**Trạng thái.** Chủ sản phẩm giao Claude chốt QĐ-01..10 trong chat ngày 10/12/2026 sau hai review
độc lập. Registry ghi [VDR-AUTHOR-REVIEW-R8@r1](../../decisions/proposals/publication/VDR-AUTHOR-REVIEW-R8.r1.toml)
ở `PENDING`: đây là hướng sản phẩm theo ủy quyền, chưa phải signoff digest. Triển khai: lát 1 chỉ
sửa viền focus của dialog. Lát 3 (#1002) triển khai `#submitted-revision`. Lát 4 (#1003) triển khai
`#desk-review`, `#exact-review` và `#review-appeal` trong
[desk_review.rs](../../../apps/vink-web/src/pages/desk_review.rs): `IMPLEMENTED`. Esc ở bước Xem xét lại
không cần hook mới trong primitive `Dialog`: bước tự tiêu thụ phím Escape, còn `on_dismiss` của Bàn
viết hỏi bước đang mở trước khi đóng.

Ngày 26/12/2026 chủ sản phẩm yêu cầu bố cục gọn hơn cho `#desk-review` và `#exact-review`. Đích thiết kế nằm ở
[Bản gọn](#bản-gọn-26122026), chưa triển khai. Các phần còn lại của trang mô tả giao diện đang chạy.

**Bằng chứng #1003.** Unit Web `desk_review::tests` (thứ tự R8, không RevisionId trên màn, link bản,
Sửa bài theo luật exact, quyết định cũ, bước thay nội dung) và các bước Web trong scenario `review`,
`notifications`, `publication`, `evaluator-message` đã cập nhật theo cây vùng này. `review` và
`notifications` chạy đạt ở máy local. `publication` và `evaluator-message` dừng ở hai lỗi có sẵn trên
develop, ngoài Kiểm duyệt (focus sau “Gửi lại” ở Editor; tab người đọc treo sau bước #732); các bước
R8 của chúng trước điểm dừng đều đạt. Lệnh, SHA và kết quả từng AC ghi trong PR của #1003. Ảnh đối
chiếu D1–D5, M1–M3, P1 và regression Web đầy đủ thuộc phiên capture sau, chưa ghi kết quả.

**Nguồn thiết kế.** [Canvas Kiểm duyệt R8](https://claude.ai/artifact/DBaEnxG73DByEbzEQsekkb)
(Claude Design, riêng tư; artboard R7, D1–D5, M1–M3, P1, V1, V2). Phiên ghi tài liệu này không mở
được canvas. Cây vùng và trạng thái dưới đây dựng từ QĐ chép nguyên văn trong #999–#1003 và mã tại
mốc trên; số đo pixel ngoài các cỡ chữ đã chốt chưa đối chiếu với artboard. Lát 3 và 4 so ảnh với
artboard trước khi ghi kết quả.

## Quyết định áp dụng

| ID | Nội dung | Lát |
| --- | --- | --- |
| QĐ-01 | Hướng A: kết quả kiểm duyệt đứng đầu (24/600, icon màu, không ô nền) → một thẻ tác phẩm + trạng thái công khai → lời nhắn (nhãn hiện “Lời nhắn kiểm duyệt”) → hàng mở rộng Lịch sử. Tiêu đề dialog “Kiểm duyệt” hạ về 14/600 màu phụ. Thay R7 CHOICE-02. | 4 |
| QĐ-02 | Không hiện RevisionId thô, không đánh “Bản N” phía client. Bỏ nhãn “Thời điểm chụp bản / quyết định”; dùng “Quyết định lúc …” dưới kết quả và “Tạo lúc …” cạnh link bản. | 3, 4 |
| QĐ-03 | “Xem bản đã gửi” luôn neo WorkId + RevisionId và có cho mọi bản đã gửi duyệt. “Xem trang công khai” (Reader `/w/{id}`) là link phụ, chỉ khi có pointer, đặt trên dòng trạng thái công khai. Hai link không thay thế nhau. “Đang công khai bản này” chỉ khi pointer.revision_id = revision đang xem. | 3, 4 |
| QĐ-04 | Màn “Bản đã gửi” chỉ cho chủ tác phẩm, lifecycle Active, tài khoản chưa xóa, bản đã gửi duyệt. Còn lại → 404, đúng ranh giới của `/publication/review`. | 2, 3 |
| QĐ-05 | Nội dung đi qua cùng projection với `/publication` và renderer chỉ đọc của Reader; không kéo Thấm, Nhận xét, lượt xem hay logic pointer. | 2, 3 |
| QĐ-06 | API chỉ trả `work_id, revision_id, title, document, tags, created_at`; kết quả trên banner lấy từ `/publication/review` tải song song. | 2, 3 |
| QĐ-07 | “Sửa bài” có trong dialog theo đúng luật của trang exact: quyết định hiện hành, server báo `action_required`, chưa có hồ sơ xem xét lại. Link thật tới `/desk/{id}`, đi qua leave guard. | 4 |
| QĐ-08 | Xem xét lại là một bước thay nội dung dialog: focus vào ô lý do; ←, Hủy hoặc Esc về kết quả, giữ chữ, focus nút Xem xét lại; Esc lần nữa mới đóng. CTA “Gửi yêu cầu”, Hủy dạng text. | 4 |
| QĐ-09 | Quyết định cũ (WorkId + RevisionId + DecisionVersion): chip “Quyết định trước đây” cạnh kết quả, một dòng nói trạng thái hiện tại của chính bản đó, không nút hành động. | 4 |
| QĐ-10 | Bốn PR tuần tự: SSOT + sửa viền focus → API đọc bản → màn Bản đã gửi → UX R8. Không migration. Regression Web đầy đủ sau PR cuối. | 1–4 |

### Phần R7 bị thay

- **CHOICE-02** (khối kết quả tonal → dòng công khai → lời nhắn → metadata/lịch sử) được thay bằng QĐ-01.
  Khối nền `surface-container-low`, ô nền icon và vùng `#review-metadata` không còn trong cây.
- **Dòng “Nhận dạng và thời gian”** của bảng trạng thái R7 được thay bằng QĐ-02: không hiện
  `RevisionId`, không có hai nhãn “Thời điểm chụp bản” và “Thời điểm quyết định”. Giờ quyết định đi
  dưới kết quả, giờ tạo bản đi cạnh link bản. `RevisionId` vẫn là khóa của link, lịch sử và
  `data-*` cho test, không là chữ trên màn hình.
- Các dòng khác của R7 (Lượt xem, Editor, CHOICE-01, CHOICE-03, lỗi/thiếu quyền/lịch sử rỗng)
  giữ hiệu lực.

### Thay đổi trình bày của kết quả kiểm duyệt (#1154)

Overlay `#desk-review` mở từ Bàn viết rút gọn trình bày theo
[#1154](https://github.com/loveoverflowcom/vink/issues/1154). Ngày 25/12/2026 chủ sản phẩm yêu cầu
trang `#exact-review` từ Thông báo dùng cùng bố cục đó. Hai nơi dựng từ một cây trong
`revision_review`. Không đổi API, quyền hay nghĩa dữ liệu của QĐ-02/03; phần trình bày của QĐ-01,
QĐ-02 và nhãn “Đang công khai bản này” ở QĐ-03 được thay như sau:

- **Hai nhãn trạng thái độc lập:** kết quả kiểm duyệt và trạng thái công khai tách thành hai
  pill icon + chữ (`#review-publication` chỉ rút thành “Đang công khai” khi `pointer.revision_id`
  trùng bản đang xem; giữ nguyên “Một bản khác đang công khai”, “Chưa có bản công khai”,
  “Chỉ mình tôi”, “Đã gỡ tác phẩm”, “Đã xóa tác phẩm”, “Chưa rõ trạng thái công khai”).
- **Tên tác phẩm và thời gian:** bỏ thẻ lồng `.vk-review-work`; tên tác phẩm là tiêu đề chính
  (24/600); giờ rút thành một dòng gọn `HH:MM · DD/MM/YYYY` ưu tiên giờ quyết định (`Tạo · …`
  khi chưa có quyết định), cho phép mở đủ hai mốc “Quyết định lúc” và “Tạo lúc” qua nút
  `#review-time-toggle` bằng bàn phím hoặc cảm ứng.
- **Lời nhắn và cụm nút:** chỉ hiện vùng `#review-message` trên nền nhẹ khi có nội dung;
  bỏ dấu `·` nối giữa các liên kết; đổi “Xem bản đã gửi” và “Xem trang công khai” (hoặc
  “Xem bản khác đang công khai”) thành nút hành động xếp theo ưu tiên, desktop (544 px) đặt
  phụ trái – chính phải, mobile đặt chính trên – phụ dưới toàn chiều ngang.
- **Riêng trang `#exact-review`:** h1 gồm nhãn nhỏ “Kiểm duyệt” và nhãn kết quả; tên tác phẩm là h2.
  Không có Đóng; các nút rộng theo chữ, cùng hàng từ trái, nút chính trước, xếp dọc khi hẹp.

## Bản gọn (26/12/2026)

**Trạng thái.** Đích thiết kế theo yêu cầu của chủ sản phẩm trong chat, chưa phải signoff digest và chưa có mã.
Bản vẽ: [Hộp thoại Kiểm duyệt · bản gọn](https://claude.ai/artifact/VRpD7eg9ZmMQEVEyfY4Aeb) (Claude Design,
riêng tư) và [ảnh cùng tệp nguồn trên Drive](https://drive.google.com/drive/folders/1WyUVCVMXBqdQ477dtqM-7mdZwnVqMFOd),
gồm sáng/tối, trang từ Thông báo và 390 px. Khi triển khai, phần này thay phần trình bày của #1154 và
nhãn giờ của QĐ-02 trên hai màn này. Quyền, link theo WorkId + RevisionId và bước Xem xét lại giữ nguyên. API cần
thêm một trường, xem “Cần có trước khi triển khai”.

**Ưu tiên đọc:** kết quả → tên tác phẩm → ai phản hồi và lý do → việc làm tiếp. Dữ kiện khác mở ngay trong khung phản hồi.

```text
Cây chung (#desk-review, #exact-review)
  Row — Chip kết quả (icon + chữ 15/600, cao 34, radius.full) · trạng thái công khai (14/400, on-surface-variant) · Đóng
    Quyết định cũ: “Quyết định trước đây” thay chỗ trạng thái công khai
  Heading — tên tác phẩm, Literata 26/600, chữ lớn duy nhất
    Text — quyết định cũ: trạng thái hiện tại của chính bản đó, ví dụ “Bản này hiện đã được duyệt.”
  Region — phản hồi, nền surface-container, bo 20; có mặt ở mọi bản đã có quyết định
    Row — avatar tròn 44 · tên 16/600 (Moderator kèm nhãn vai trò) · “Phản hồi lúc HH:MM · DD/MM/YYYY” 13/400
    Text — lý do hoặc lời nhắn 18/500, on-surface
    TextButton “Xem thêm” / “Thu gọn” + mũi tên — 15/600 màu primary, không nền, không viền; đóng mặc định
    Panel — mở ngay dưới nút, trong cùng khung, không đường kẻ
      Button + icon, không viền, radius.full, rộng hết khung — Xem bản đã gửi · Xem bản khác đang công khai
      List — “Các lần trước”: kết quả + giờ, cả hàng mở đúng bản
  Row — hành động, radius.full: một nút Filled; một nút Tonal là “Xem xét lại” khi server cho phép,
    hoặc “Xem bản đã gửi” khi bản này đang công khai
```

| Điểm | Quy tắc |
| --- | --- |
| Tiêu đề | Không hiện chữ “Kiểm duyệt”. Hộp thoại và h1 của trang exact vẫn mang tên đó cho trình đọc màn hình. |
| Chip kết quả | “Đã duyệt” dùng `success-container`, “Từ chối” dùng `error-container`, “Chờ duyệt” dùng `warning-container`, chữ và icon theo màu `on-*` tương ứng. Chip không bấm được, không viền. Luôn có chữ, không chỉ dựa vào màu. Trạng thái công khai đứng cạnh chip bằng chữ thường. |
| Người phản hồi | Bot: “Vink Bot” và ảnh robot. Moderator: bút danh và ảnh đại diện công khai hiện tại, kèm nhãn “Moderator”. Admin: chữ “Admin” và khiên-sao trên nền `primary`, không hiện tên. Quy tắc ở [MOD-04](../moderation/README.md#mod-04). Tên không phải liên kết; không hiện @handle hay ID. Avatar là trang trí, tên và vai trò là chữ thật. |
| Moderator không còn hồ sơ công khai | Hiện “Moderator” với khiên-dấu-tích, không để trống và không dùng tên cũ. |
| Lý do | Chữ lớn nhất sau tên tác phẩm, luôn hiện, không phải mở thêm. Giữ xuống dòng của người viết. |
| Hình dạng nút | Mọi nút hành động, kể cả nút trong phần mở thêm, bo `radius.full` và cao 48 px. |
| Xem thêm | Nút chữ nằm dưới lý do, trong khung phản hồi, vùng bấm cao 44 px. Không có khung, vòng tròn hay hàng “Chi tiết” riêng. Ẩn nút khi không có gì để mở. Mở ra thì lý do giữ nguyên vị trí. |
| Giờ | Chỉ một mốc `decided_at`, nhãn “Phản hồi lúc”, đứng dưới tên. Không hiện “Tạo lúc”. Chưa có quyết định thì không hiện giờ. Màn Bản đã gửi giữ “Tạo lúc …”. |
| Nút Filled | Đúng một nút: “Sửa bài”, rồi “Xem xét lại”, rồi “Xem trang công khai” khi bản đang xem là bản công khai, còn lại là “Xem bản đã gửi”. Áp dụng cả khi chờ duyệt và xem quyết định cũ. Nút đã đứng ở đây không lặp lại trong phần mở thêm. |
| Nút trong phần mở thêm | Chữ và icon màu `primary`, không viền, xếp dọc. Nền `surface` ở theme sáng, `secondary-container` ở theme tối để nổi trên khung. |
| Quyết định cũ | Theo QĐ-09: không “Sửa bài”, không “Xem xét lại”. |
| Từ chối thiếu lời nhắn | Vẫn hiện người phản hồi và “Không có lời nhắn.”. |
| Kết luận xem xét lại | Lý do kết luận thay lời nhắn gốc, người phản hồi là “Admin” theo MOD-10. Hồ sơ đang mở hiện trạng thái dưới lời nhắn. |
| Desktop | Hộp thoại rộng 480 px, hành động căn phải, nút chính ngoài cùng bên phải. Trang exact căn trái, nút chính trước. |
| Dưới 760 px | Sheet neo đáy, nút rộng hết hàng, nút chính trên, nút phụ dưới. |
| Tương phản | Chữ ≥ 4,5:1 ở cả hai theme. “Xem thêm” và nhãn nút trong phần mở thêm đo được từ 5,8:1 trở lên. |
| Bàn phím | Nút Xem thêm báo `aria-expanded`, giữ focus khi mở và đóng. Escape đóng hộp thoại, không dừng ở phần mở thêm. |

**Cần có trước khi triển khai.** `AuthorWorkDecision` chưa trả nguồn quyết định. API phía tác giả cần thêm trường này
với ba giá trị bot, moderator, admin. Riêng moderator kèm bút danh và ảnh công khai khi còn hồ sơ. Không trả ID, và không
trả tên của Admin. Khi nguồn vắng hoặc không nhận ra, bỏ avatar và tên, chỉ giữ giờ và lý do; không đoán là bot.

**Quyết định cũ của Moderator.** Hiện bút danh và ảnh công khai hiện tại cho mọi quyết định tác phẩm do Moderator ra,
kể cả trước ngày bật tính năng. Chủ sản phẩm chốt trong chat ngày 27/12/2026.

**Còn mở.** Tên “Vink Bot” và ảnh robot là đề xuất.

## Cây vùng

Theo [quy ước URL](../../architecture/canonical-urls.md), liên kết cũ
`/ban-viet?review=…&revision=…&decision=…` chuyển hướng tới `/desk` và giữ đúng ba khóa.

```text
Overlay #desk-review (Sheet; giữa màn ≥ 760 px, neo đáy < 760 px)
  Region #entry-heading — “Kiểm duyệt” label 14/600 on-surface-variant + Đóng
  Article — cây chung (#1154), tiêu đề tác phẩm h3

Screen #exact-review (/desk?review=…&revision=…&decision=…)
  BackLink #desk-decision-back — Bàn viết
  Article — cây chung; #review-verdict có h1 “Kiểm duyệt” + kết quả, tiêu đề tác phẩm h2

Cây chung (#1154)
  Region #review-verdict — nhãn kết quả + nhãn công khai #review-publication
    Chip #review-superseded — “Quyết định trước đây”, chỉ khi đích là quyết định cũ (QĐ-09)
  Region #review-work — tên tác phẩm của đúng bản đang xem, page-title 24/600
    Button #review-time-toggle — giờ gọn, mở “Quyết định lúc” và “Tạo lúc”; khi chưa có quyết định
      chỉ còn “Tạo · …”
    Text #review-current-state — quyết định cũ: trạng thái hiện tại của chính bản đó (QĐ-09)
  Region #review-message — nhãn hiện “Lời nhắn kiểm duyệt” + lời nhắn; lý do kết luận thay lời nhắn gốc
  Row #review-actions — Sửa bài (QĐ-07) · Xem xét lại (khi server cho phép) · link bản đã gửi và
    trang công khai; quyết định cũ chỉ còn link
  Disclosure #desk-review-history — hàng mở rộng “Lịch sử”, đóng mặc định
    Item — kết quả · giờ quyết định · “Xem bản này” (WorkId + RevisionId)

Step #review-appeal (thay nội dung #desk-review-content, QĐ-08)
  Region #appeal-heading — nút ← quay lại + tên bước
  Field #appeal-reason — “Lý do (không bắt buộc)”, ≤ 2.000 ký tự, IME
  Row #appeal-actions — Gửi yêu cầu (chính) · Hủy (text)

Screen #submitted-revision (/desk/{WorkId}/revisions/{RevisionId}, V1/V2)
  BackLink — “Kiểm duyệt”, mở lại dialog của đúng tác phẩm
  Banner #submitted-banner
    Title — “Bản bạn đã gửi duyệt” + nhãn kết quả lấy từ /publication/review, cùng nhãn với màn Kiểm duyệt
    Text — “Tạo lúc …”
    Text — “Bản này không thay đổi được · Chỉ bạn mở được trang này.”
      hoặc khi bản này là pointer: “Bản này đang công khai · Xem trang công khai”
    Row — “Sửa bài” (link /desk/{id}) + chú thích “Mở bản nháp hiện tại trong Bàn viết”
  Article #submitted-content — tiêu đề lúc gửi, thẻ của bản, thân bài chỉ đọc của Reader
```

## Trạng thái

| Vùng | Dữ liệu | Cách hiện |
| --- | --- | --- |
| Kết quả | Đã duyệt, chờ, chuyển người duyệt, từ chối, giữ nguyên, chưa nhận diện | Nhãn kết quả hiện hành ở page-title, icon theo tone. Trạng thái chưa nhận diện không suy ra duyệt. |
| Kết quả | Quyết định cũ (DecisionVersion không còn hiện hành) | Chip “Quyết định trước đây” cạnh kết quả; một dòng trạng thái hiện tại của chính revision đó; không Sửa bài, không Xem xét lại. |
| Công khai | Pointer trỏ bản này | “Đang công khai” + “Xem trang công khai”. |
| Công khai | Pointer trỏ bản khác / không có pointer / chưa rõ | Nói đúng trạng thái công khai hiện tại; link trang công khai chỉ khi có pointer; không gắn “Đang công khai” cho bản đang xem. |
| Link bản | Bản đã gửi duyệt (có dòng `work_revision_moderation`) | “Xem bản đã gửi” + “Tạo lúc …” từ `revision.created_at`. Bản chụp chưa gửi không có link. |
| Lời nhắn | Có / thiếu / lý do kết luận | Nhãn “Lời nhắn kiểm duyệt”. Bản từ chối thiếu lời nhắn: “Không có lời nhắn.” Lý do kết luận thay lời nhắn gốc. |
| Hành động | `action_required`, chưa có hồ sơ, quyết định hiện hành | “Sửa bài” và “Xem xét lại” theo server. Hồ sơ đã gửi: receipt hiện có, không hủy. |
| Xem xét lại | Đang soạn, IME tổ hợp, đang gửi, lỗi phục hồi được, đã ghi nhận | Gửi khóa khi IME còn tổ hợp và khi đang gửi; giữ chữ khi lỗi và khi quay lại; “Đã ghi nhận · Đang xem xét” sau receipt. |
| Lịch sử | Rỗng / có mục | Ẩn hàng Lịch sử khi rỗng. “Xem bản này” dẫn tới đúng bản đã gửi. Khi mở quyết định cũ, các mục của cùng bản chỉ cho đọc. Quyết định hiện hành của một bản khác vẫn có “Xem xét lại” khi server cho phép. Nút mở cùng bước `#review-appeal`. |
| Dialog | Đang tải / lỗi tạm thời / thiếu quyền hoặc sai đích | Giữ hành vi hiện hành: đang đọc, “Thử lại” chỉ gửi GET, thông báo riêng cho đích không mở được. |
| Bản đã gửi | Đang tải / 200 / 401 / 404 / 503 | Tải nhẹ; nội dung + banner; mời đăng nhập; “Không mở được bản này”; “Thử lại” chỉ gửi GET. |
| Bản đã gửi | `/publication/review` lỗi | Vẫn hiện nội dung; banner không có chip kết quả, có “Thử lại”. |
| Bản đã gửi | Phiên đổi hoặc đăng xuất | Xóa nội dung, bỏ phản hồi đến muộn của phiên trước. |

## Bố cục và tương tác

- **Phân cấp.** Tên tác phẩm là chữ lớn duy nhất trong nội dung (page-title 24 px, 600); kết quả và
  trạng thái công khai là hai nhãn (#1154). Tiêu đề dialog “Kiểm duyệt” dùng label 14 px, 600,
  `on-surface-variant`. Không ô nền icon, không khối tonal bao kết quả.
- **Link.** “Xem bản đã gửi” và “Xem trang công khai” là `<a href>` thật, không thay thế nhau.
  “Sửa bài” là link thật tới `/desk/{id}` để đi qua leave guard.
  Chỉ một nút được nhấn mạnh, ưu tiên “Sửa bài”, rồi “Xem xét lại”, rồi liên kết đầu tiên.
  “Xem trang công khai” chỉ đứng trước “Xem bản đã gửi” khi chính bản đang xem là bản công khai.
- **Dialog.** Giữ primitive `Dialog` kiểu Sheet: Escape/Back/Đóng, nền inert, focus ban đầu vào tiêu
  đề, focus trả về nút đã mở hoặc tiêu đề Bàn viết. Viền focus quanh tiêu đề theo modality mở:
  bấm chuột/chạm trên hàng không vẽ viền; Tab rồi Enter vẽ viền ≥ 3:1; mở khi modality không rõ
  (deep link, tải lại, lịch sử) theo heuristic `:focus-visible` của primitive và phím Tab đầu tiên
  vẽ viền ở control kế tiếp. CSS focus toàn hệ thống không đổi (#1000).
- **Xem xét lại (QĐ-08).** Nút “Xem xét lại” thay nội dung dialog bằng bước lý do và đưa focus vào ô
  lý do. ←, Hủy hoặc Escape quay về kết quả, giữ chữ, focus về nút “Xem xét lại”; Escape lần nữa mới
  đóng dialog. “Gửi yêu cầu” mới tạo POST; chống gửi trùng và giữ đúng target.
- **Trang exact.** h1 gồm “Kiểm duyệt” và kết quả; phân cấp theo #1154 ở trên. Nút rộng theo chữ, cùng hàng, nút chính trước; chỉ
  xuống hàng full width khi hẹp hoặc chữ 200%. Lịch sử là hàng mở rộng như trong dialog.
- **Bản đã gửi.** Thân bài dùng renderer chỉ đọc của Reader (Literata, giữ đoạn và khổ thơ), không
  editor, không Thấm, Nhận xét hay lượt xem. Lối “Kiểm duyệt” mở lại dialog của đúng tác phẩm.
- **Responsive và theme.** Ở 320/390/1024/1280/1440 CSS px, chữ 100/150/200%, sáng/tối: không cuộn
  ngang (dung sai 1 CSS px), mọi action ≥ 44 CSS px, chữ ≥ 4,5:1, focus-visible ≥ 3:1; tên và lời
  nhắn dài xuống dòng; reduced motion không mất thông tin.

## Kiểm theo lát

| Lát | Phạm vi kiểm |
| --- | --- |
| #1000 | `verify static docs`, render đặc tả, `decision query VDR-AUTHOR-REVIEW-R8`; unit ba nhánh modality của primitive; scenario Web review kiểm viền theo chuột, bàn phím và deep link. |
| #1001 | Contract JSON/Protobuf và test PostgreSQL theo [PUB-SUBMITTED-READ-01](submitted-revision.md). |
| #1002 | Màn Bản đã gửi: route, banner V1/V2, riêng tư, trạng thái; ảnh 390/1280, sáng/tối, chữ 100/200% so V1/V2. Khi bản chưa đọc được `/publication/review`, banner chỉ nói “Bản này không thay đổi được.”, không suy ra công khai hay riêng tư. |
| #1003 | Dialog, exact, Xem xét lại, quyết định cũ; ảnh so D1–D5, M1–M3, P1; regression Web đầy đủ sau lát này. |
