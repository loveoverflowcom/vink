# LayoutSpec R4.3 · Bàn viết, Khám phá và điều hướng Web

**DESIGN_PROPOSED · `fidelity: NO_APPROVED_REFERENCE`**

Source đối chiếu `develop@2712145b08a6a4c7a12c1d57033ecd2a5bd33b26`. Đặc tả này tổng hợp phần R4.3
truy được từ repo và issue #414; lời chốt từng DQ và lịch sử R4.1/R4.2 nằm trên issue và Git history.

## 1. Intent và References

- Người đọc tìm, lọc và mở đúng tác phẩm công khai. Người viết mở và phục hồi danh sách riêng, hoặc
  tạo bản thảo đầu tiên. Rail và thanh dưới phản ánh vị trí hiện tại mà không lấn át nội dung.
- [Epic #401 và delta R4.3](https://github.com/loveoverflowcom/vink/issues/401#issuecomment-7102228596)
  ghi hướng đã chọn. [Kết quả cũ #414](https://github.com/loveoverflowcom/vink/issues/414#issuecomment-7102229465)
  dẫn commit local `2c4f5fb` chưa truy được trong lượt này.
- [Drive R4](https://drive.google.com/drive/folders/1aJ-i-Y6I4zP2ia0JqmTicUf8juKaWRO8),
  [Canvas R4.3](https://claude.ai/artifact/KnQb9QuEfQKjxpyxzALCiN) và
  [Stitch ZIP đính kèm #414](https://github.com/loveoverflowcom/vink/issues/414#issuecomment-7099440249)
  đều `NOT_INSPECTED`. Canvas và Stitch là concept. Khi dùng để nghiệm thu thị giác, cần đúng file
  hoặc revision, quyền đọc và phân loại theo [sổ mốc](visual-anchors.md). Folder Drive là đầu mối
  do issue chỉ tới, chưa xác minh nội dung revision.

## 2. Khung và Invariants

| Phần | Đặc tả |
| --- | --- |
| Nền, cột, thẻ | Nền trang và điều hướng dùng `bg-page` / `bg-nav`. Thẻ riêng dùng `bg-content`, bo đều `radius.card` 20 px, khe 8 px. Trục chính `size.page-column` 48rem, gutter hẹp 16 px. |
| Chữ và control | H1 `type.page-title` Be Vietnam Pro 600, 24 px (22 ở mobile). Nhan đề tác phẩm dùng Literata. Dùng `radius.control-56/48/40` (16/14/12 px) theo chiều cao. Giá trị thuộc [token SSOT](../../packages/ui-system/shared/tokens.json). |
| R4-INV-01 · Nội dung | Giữ quyền riêng tư, chữ chưa lưu, Unicode/IME, cấu trúc dòng và focus. Phân biệt nháp với bản công khai, trạng thái duyệt với đối tượng đọc, số 0 với số chưa đọc được. |
| R4-INV-02 · Phục hồi | Bỏ Tải lại thường trực, giữ thao tác theo trạng thái: thử lại, cursor không còn hợp lệ, đối soát lần tạo chưa xác nhận, về phần đầu. Dữ liệu tải thành công còn hữu ích trong cùng phiên khi refresh tạm lỗi. |
| R4-INV-03 · Điều hướng | Duy trì URL/link thật, lịch sử Back/Forward, tên truy cập và tín hiệu selected. Kiểm khu vực ẩn khỏi Tab và cây accessibility. |
| R4-INV-04 · Tương tác | Ổn định node nhập trong cùng ngữ cảnh, tránh submit/đóng do phím của IME. Tôn trọng reduced motion và kiểm cả forced colors. |

## 3. Shell, rail và thanh dưới

Thứ tự Khám phá → Bàn viết, mục Tài khoản ở cuối. Dưới 760 px dùng thanh dưới và safe area. Từ
760–1099 px giữ rail 96 px, mở điều hướng đầy đủ bằng hộp thoại. Từ 1100 px theo chế độ rail và
preference (mở rộng 220 px, thu gọn 96 px). Điều hướng không đổi route mặc định `/`.

DQ-11 giữ hai lựa chọn: bác thẻ tài khoản ở chân rail và dùng nền trang cho mục Tài khoản khi mục này có chữ.
[#413](https://github.com/loveoverflowcom/vink/issues/413) gỡ nút Giao diện khỏi rail mở rộng,
thu gọn và hộp thoại. Theo [#576](https://github.com/loveoverflowcom/vink/issues/576), chỉ thành viên
Active đã xác nhận mới chỉnh Giao diện tại Cài đặt (`/settings`). Mặc định 100%, Lớn 125%. Trước khi
phiên được xác nhận, màu theo hệ thống, chữ 100% và rail theo ngữ cảnh. Stress 200% có phương pháp
và metadata riêng.

Giữ tên đích và `aria-current="page"` theo [#427 AC-04](https://github.com/loveoverflowcom/vink/issues/427#acceptance).
Thanh dưới và rail ở mọi kích thước dùng biểu tượng nét viền cho mục chưa chọn và tô đặc
mục hiện tại. Khám phá, Bàn viết, Tài khoản, Kiểm duyệt và Thông báo dùng các cặp trong
[danh mục chung](../../packages/ui-system/shared/icons.json). Chuông cũng được chọn khi mở
bảng thông báo. Khi chuyển trang bằng bàn phím hoặc lịch sử, biểu tượng theo cùng trạng thái
với nền và nhãn. Nút Đăng nhập chỉ có một biến thể. Việc đổi
Giao diện qua Tài khoản trong khi đang viết đi qua guard rời editor. Thiết kế lối tắt và canvas editor thuộc [#428](https://github.com/loveoverflowcom/vink/issues/428).

[#520](https://github.com/loveoverflowcom/vink/issues/520) cập nhật mục Tài khoản khi đã đăng nhập.
Rail mở rộng và hộp thoại tablet hiện avatar tròn 32 px cạnh nhãn “Tài khoản”. Rail thu gọn
chỉ hiện avatar, giữ tên truy cập “Tài khoản”, trạng thái chọn và focus. Thanh dưới hiện avatar
32 px trong pill, nhãn bên dưới. Khách giữ nhãn và biểu tượng theo khả năng đăng nhập.

### Tài khoản · #521

[#521](https://github.com/loveoverflowcom/vink/issues/521) ghi hướng bố cục chủ sản phẩm đã chọn.
Trên `/me` khi phiên hoạt động, avatar chữ 64 px và bút danh làm H1 trong khối đầu. Chuông mobile
nằm ở mép phải theo quyền phiên. Bên dưới là “Xem hồ sơ” và “Chỉnh hồ sơ”, hai link có icon và
xuống dòng khi thiếu chỗ. Khách giữ tiêu đề form hiện có và H1 trong cây trợ năng.

- CHOICE-02 dùng một lần đọc hồ sơ chính chủ theo phạm vi phiên và đọc lại khi nhận tín hiệu đổi hồ sơ.
  “Xem hồ sơ” hiện khi có địa chỉ tác giả hợp lệ, kể cả tên gợi ý chưa xác nhận. Khi thiếu địa chỉ, dẫn bằng lời
  tới “Chỉnh hồ sơ”. Khi lỗi, hiện trạng thái và cho thử lại.
- CHOICE-01 gom “Quyền riêng tư”, email xác minh, “Giao diện” và
  “Đăng xuất” dưới H2 “Cài đặt” theo quyền hiện có. Quyền riêng tư trỏ thẳng tới vùng policy
  trong Chỉnh hồ sơ. Khối mật khẩu mở tại chỗ và giữ form đã mở trong cùng phiên. Email hiện
  trạng thái hoặc tác vụ xác minh có thật. Giao diện dùng vùng điều khiển duy nhất của thành
  viên có phiên Active đã xác nhận. Đăng xuất dùng luồng đọc lại phiên hiện có.
- Khối nền tonal bo theo token R4 và dùng font UI. Hàng tương tác có vùng bấm tối thiểu 44 CSS px.
  Ưu tiên một cột ở màn hẹp, giữ thứ tự bàn phím và nhãn tiếng Việt đầy đủ. Kiểm Chrome ở hai
  theme, 320/390 px và desktop, 100%/150% cùng stress 200% riêng.

Tham chiếu là hướng bố cục đã chọn trong #521. LayoutSpec R4.3 giữ `DESIGN_PROPOSED` và
[`VDR-SOCIAL-GRAPH@r2`](../decisions/proposals/social-graph/VDR-SOCIAL-GRAPH.r2.toml) vẫn `PENDING`.

## 4. Khám phá

- Header dùng chung gồm logo Vink, H1 Khám phá và nút tìm ở cuối hàng. Logo thẳng mép đầu
  của danh sách, là đích Tab đầu tiên và mở trang chủ. Giữ khoảng cách `space-3` giữa mép vùng bấm logo và H1.
  Thanh chế độ có Tất cả, Đang theo dõi khi feed bật và Session xác nhận scope đủ quyền, và Xếp hạng tác giả khi cờ
  Reputation bật. Nhãn đầu tiên căn theo mép đầu của cột header và danh sách. Vùng bấm
  vẫn giữ đệm bên trong viewport. Mục hiện hành dùng `aria-current` và gạch chân 3 CSS px.
  Link rộng theo nhãn, cao tối thiểu 48 CSS px và xuống hàng khi thiếu chỗ.
- Khi mở tìm (#717), dock thay header, logo và thanh chế độ duyệt. Dock có bộ chọn
  phạm vi riêng Tất cả / Tác phẩm / Tác giả. Điều hướng, tải theo scope và trạng thái
  của từng nguồn theo [LayoutSpec Search và Xếp hạng](../domains/discovery/search-reputation-r1.md).
- Cuối trang là khối [Về Vink](../domains/accounts/legal-pages-design.md) (#1238), cách danh sách 40px, hiện ở mọi
  trạng thái danh sách và có sẵn trong HTML từ server.
- **URL trực tiếp Đang theo dõi (#704, thay guard của #566/#621).** Khám phá là công khai.
  `/?mode=following`, kể cả có anchor `#work-…`, chỉ mở chế độ cho thành viên đã xác nhận khi feed
  bật. Khi phiên chưa xác nhận (SSR, no-JS, lần kiểm đầu hoặc chưa kiểm được), trang hiện Tất cả công
  khai với `aria-current`, bộ lọc và `WorkResults` có sẵn, giữ URL để thành viên hợp lệ vẫn vào được.
  Khách, phiên thiếu bút danh, tài khoản bị tạm khóa hoặc feed tắt được thay URL (replace) bằng URL
  công khai tương ứng: giữ scope, `q` và thẻ công khai, bỏ cursor và anchor của feed. Vùng kết quả
  không có lời mời theo dõi, CTA Đăng nhập hay Auth tự mở; Đăng nhập vẫn ở rail/thanh dưới. Khi
  thành viên đăng xuất hoặc hết phiên đã xác nhận, các hàng riêng tư bị gỡ ngay rồi trang về Tất cả.
  Trong lúc Session kiểm lại phiên của thành viên, vùng giữ H2 Đang theo dõi và “Đang kiểm tra
  phiên…”, không hàng nào. H2 của vùng vẫn làm nhãn và đích focus khi quay từ Reader.
- Theo [#522](https://github.com/loveoverflowcom/vink/issues/522), nút mở tìm ở Khám phá
  dùng `IconButton` Standard. Khi nghỉ, icon nằm trực tiếp trên nền cha. Khám phá giữ vùng bấm
  56 px trên desktop và 48 px trên mobile. Nút quay lại và xóa chữ dùng nền của ô tìm đang mở.
  Giữ mặt nền ô nhập và các trạng thái hover, pressed, focus-visible,
  forced-colors và reduced motion. [Search R5 #621](../domains/discovery/search-design.md#delta-khám-phá-621)
  quy định search pill và trạng thái không tìm thấy tác phẩm.
- **Hàng bài phẳng ([`VDR-DESK-TABS@r2`](../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml), [#1346](https://github.com/loveoverflowcom/vink/issues/1346)):**
  danh sách bài ở Khám phá (Tất cả, Đang theo dõi, trang thẻ, kết quả tìm) đặt chữ thẳng trên `bg-page`,
  không nền thẻ, không bo góc, cách nhau bằng một nét 1 px `outline-variant` (hàng đầu không có nét).
  Thứ tự DOM giữ nhan đề trước để đọc tiêu đề và giữ thứ tự Tab từ tác phẩm tới tác giả; dòng dạng bài
  (`tertiary` 500, không nền viên) · ngày công khai đầu (`on-surface-variant`, ngày lịch thiết bị) vẽ
  lên trên nhan đề Literata 21/600; trích đoạn giữ xuống dòng của thơ, tối đa 4 dòng (15/1,55 hẹp;
  17/1,6 khi hàng rộng từ 32 rem, dài nhất `measure` 42 rem); hàng cuối tự xuống dòng với tác giả bên
  trái (avatar tròn 1,75 rem, bút danh sans 14/500 màu `on-surface`, không rút gọn tên dài) và số liệu
  màu phụ (`PublicWorkStats` biến thể `Quiet`: icon 20 px, số 14/400, khe 5 và 14 px, `on-surface-variant`,
  quy tắc `VDR-WORK-VIEWS@r6`) ở mép phải (căn trái khi hàng hẹp hơn 20 rem). Khung chờ dùng hàng phẳng
  `SkeletonShape::WorkRow`. Chi tiết số đo và trạng thái tại [LayoutSpec hàng bài](../domains/discovery/work-list-design.md).
- [#603](https://github.com/loveoverflowcom/vink/issues/603) thay phần lọc Web của DQ-07/10.
  Cuối hàng tab Tất cả có một IconButton Standard dùng FilterList. Khi thiếu chỗ, nút xuống hàng
  sau nhóm tab. Mỗi link trong hai nhóm catalog chọn đúng một thẻ, giữ q, bỏ cursor và đóng
  sheet. Chip × nằm ở hàng thẻ đang áp dụng. Trước hydration, details chứa cùng các đích GET.
  URL nhiều thẻ cũ hiện đủ nhãn và điều kiện AND cho đến khi người đọc thay hoặc gỡ thẻ.
- **R4-INV-06.** Ở chế độ Tất cả, SSR `/?q=…` mở dock và hiện q. Đóng bằng nút hoặc Esc bỏ q
  và cursor, giữ bộ lọc thẻ đã áp dụng và trả focus theo ngữ cảnh. Trang chi tiết `/tags/:tagId/:slug`
  dùng trường “Tìm trong thẻ” riêng, ngoài hợp đồng mở/đóng dock này.
- **#427 AC-01/02, theo delta DQ-03.** Ở 320/390 px, Mặc định 100% và Lớn 125%, thanh tab giữ
  đủ nhãn. Khi dock đóng ở Tất cả, logo và nút Tìm cùng một hàng, nút Lọc thẻ theo hàng tab và trang không
  cuộn ngang. Chrome Tab lần lượt qua mỗi link một lần. Cây trợ năng có một vùng
  “Chế độ Khám phá” với đúng các link theo thứ tự. Kiểm stress 200% riêng.

## 5. Bàn viết

### 5.1. Header, tìm và phục hồi

H1 Bàn viết và ô “Tìm kiếm” trong hàng công cụ danh sách. Tách chữ đang nhập khỏi query đã gửi, giữ
node qua refresh cùng phiên. Query riêng không nằm trên URL. Sắp xếp thuộc danh sách. Bỏ Tải lại
thường trực, giữ `#retry-drafts`, `#reconcile-drafts`, `#restart-drafts` khi thích hợp và
`#first-draft-page` từ phần sau. Ở nhánh phục hồi, bảo đảm focus tới đích còn điều khiển được và
có tên.

**Tìm trong kho riêng (hướng B, thay dock #531).** Header chỉ giữ H1, khóa và “Tuyển tập”; không có
nút mở hay đóng ô tìm. `#draft-search` là công cụ đầu của `#draft-tools`, đứng trước
[Trạng thái và Sắp xếp](../domains/writing/desk-pagination-design.md), dưới thanh gợi mở. Ô giãn chiếm phần còn lại
của hàng (cơ sở 12rem, tối đa 216 px cho phần cơ sở). Ở 834 và 1440 px, ba công cụ mặc định cùng hàng.
Ở 320 và 390 px, ô tìm chiếm trọn hàng đầu. Hai nút chia đều hàng sau và có thể
tách dòng khi phóng chữ.
Dưới hàng công cụ là dòng trạng thái: “Đang lọc theo …” kèm “Bỏ lọc tên”, rồi số kết quả.
Ô tìm cao 48 px, bo 24 px và dùng nền riêng theo §5.5.
Focus vẽ viền 2 px quanh cả pill (shell dùng chung của SearchBar), viền hệ thống khi forced colors.
Áp dụng cho 320/390/834/1440 px, sáng/tối, cỡ chữ 100%/150% và stress 200%.

| Trạng thái | Nội dung và thao tác |
| --- | --- |
| Chưa lọc | Ô luôn hiện cùng công cụ. Lần đầu đã xác nhận kho rỗng và ô trống thì ẩn cả hàng theo §5.2. |
| Trống hoặc đang gõ | Giữ một node nhập. Enter/nút Tìm gửi khi đã kết thúc IME. Escape không xóa chữ; nút xóa trong ô và “Bỏ lọc tên” làm việc đó. |
| Đã gửi, đang tải hoặc đã trả kết quả | Danh sách ghi “Đang lọc theo …” với cụm đã gửi. Trạng thái tải, số kết quả, kết quả rỗng và lỗi vẫn do vùng danh sách báo. |
| Xóa hoặc bỏ lọc tên | Xóa chữ đang gõ và điều kiện tên, giữ trạng thái và thứ tự đã chọn. Nếu đã áp dụng query, đọc lại đầu danh sách một lần. Focus ở lại ô tìm; nếu kho rỗng làm ẩn công cụ, focus về H1. |

[Delta #408](https://github.com/loveoverflowcom/vink/issues/408#issuecomment-7102205637)
đề xuất xóa q khi đóng; không còn bước đóng nên câu hỏi này hết hiệu lực. Tìm ngay khi gõ
vẫn chưa có quyết định. [HOW Bàn viết](../domains/writing/writing-desk-design.md) · [Lý do và đánh đổi](application-layout-rationale.md).

**Bố cục header khi có bản thảo · [#522](https://github.com/loveoverflowcom/vink/issues/522).**
H1 và ổ khóa ở đầu, “Tuyển tập” ở mép cuối. Hàng tạo bản thảo nằm trong danh sách.
Ở 100%, các control cùng hàng cách nhau 8 CSS px; tâm và chiều cao lệch tối đa 1 CSS px.
Select giữ giá trị hiện tại (“Mặc định” hoặc “Markdown”) và nhãn native “Định dạng bản thảo”
trong cây trợ năng. Theo CHOICE-02 A của [#1010](https://github.com/loveoverflowcom/vink/issues/1010),
nhãn “Định dạng” hiện trước Select, cùng nhóm `.vk-desk-create__format` với Select, ở cả danh sách
và kho rỗng. Nhãn nhìn thấy ẩn khỏi cây trợ năng để tên không lặp; nhãn và Select xuống dòng cùng nhau
và tách khỏi Select “Sắp xếp” ở `#draft-tools`.

Khi hẹp hoặc tăng cỡ chữ, cho các control xuống dòng theo thứ tự đọc và cho CTA tăng chiều cao
để chứa nguyên nhãn. [#608](../domains/notifications/design.md#2-shell-rail-chuông-thanh-dưới) chuyển Thông báo
vào thanh dưới. Giữ focus và node nhập của ô tìm theo §5.1.
Nguồn là yêu cầu của chủ sản phẩm ghi tại #522 về căn hàng và để nút tìm “cùng màu nền”.
Ảnh crop trong issue ghi nhận lỗi ban đầu. Mốc thị giác của delta là `NO_APPROVED_REFERENCE`.

### 5.2. Khách, lần đầu, đang tải và lỗi

Khách đã xác nhận dùng EmptyState trên nền `surface-container-high` căn giữa, bo 28 px,
rộng tối đa 480 px và padding 24–32 px ([#612](https://github.com/loveoverflowcom/vink/issues/612)).
Khóa 56 px dẫn vào tiêu đề và một câu hỗ trợ. CTA xếp dọc, ngang bằng nhau và cao ít nhất 48 px.
Khi mở đăng nhập, nút filled “Đăng nhập” đứng trước nút tonal “Khám phá tác phẩm”. Khi đóng,
chỉ còn nút Khám phá và thông báo chưa mở đăng nhập. Cả hai trường hợp dùng icon Explore ở đầu
nhãn. Các biến thể bút danh, tạm khóa và kiểm tra lại phiên vẫn dùng EmptyState trên nền trang.
Phiên chưa đủ quyền không đọc danh sách riêng. Lần đầu giữ minh họa và dùng chung nút “Viết”
có icon bút với danh sách có tác phẩm. Select giữ tên truy cập “Định dạng bản thảo” theo DQ-06. DQ-04 ẩn kính lúp/sắp xếp ở kho rỗng vẫn
`OPEN`; đề xuất ẩn khi ô không có chữ phải giữ node và tái kiểm khi có query hoặc lỗi.
Màn chờ, gồm cả lúc đổi tab hoặc bộ lọc, hiện [khung chờ danh sách](state-and-feedback.md#khung-chờ-danh-sách) sau 300 ms.
Khi tab có hơn một trang hoặc đang lọc, chỗ của dòng đếm được giữ sẵn để hàng đầu không tụt xuống.
Lỗi ở vùng kết quả, có Thử lại khi thích hợp, giữ hàng
đã đọc và query nếu vẫn cùng phiên. Lỗi quyền có trạng thái riêng và gỡ dữ kiện riêng tư.

### 5.3. Thẻ tác phẩm

Thẻ rời (`bg-content`, bo 20 px, khe 8 px theo R8 ở §5.4), nhan đề Literata, nhan đề trống dùng chữ nghiêng.
Ý nghĩa lượt xem được mô tả một lần cho trình đọc màn hình ở vùng danh sách theo delta #706.
Mỗi sự thật có một nhãn ngắn kèm icon (tối đa ba; r3 bổ sung tone tonal chọn lọc cho “Đã đăng”,
nhóm chờ duyệt bằng `secondary-container` và nhóm không được duyệt/ẩn/gỡ bằng `error-container`),
giữ nghĩa của “Chỉ mình tôi”, “Chưa có bản công khai”, bản mới và tên bản công khai nếu khác. Không
tách chuỗi đã render để lấy state. Cụm số liệu giữ thứ tự cố định **Thấm → Nhận xét → Lượt xem**
(delta 25/11 `D-01`, #323/#514) và dùng quy tắc hiển thị Lượt xem R7 ở §5.4. Bài riêng tư/ẩn
giữ số Lượt xem lịch sử (`OQ-1 = A`) trong khi
Thấm/Nhận xét chỉ hiển thị khi có bản công khai. Theo delta `D-02` (#323/#514), **bỏ hẳn** liên kết
“Đọc” / “Đọc bản công khai” khỏi thẻ tác phẩm Bàn viết (không có nút, vùng giữ chỗ hay tab stop
thay thế); giữ liên kết mở bản thảo của hàng. DQ-05 (giờ) và DQ-10 (dùng tertiary cho “Chờ duyệt”)
vẫn `OPEN` trong #410. Phần trình bày giờ áp dụng [chính sách Web #619](time-formatting.md). Nhóm chờ duyệt tiếp tục dùng `secondary-container`.
Xem [LayoutSpec Lượt xem r3](../domains/work-views/design.md) và [delta R4.4](../domains/moderation/desk-moderation-design.md) cho chi tiết
kiểm duyệt mở từ thẻ có ngữ cảnh.

### 5.4. Desk R5 (#614)

Hướng bố cục theo [preview đã duyệt](https://drive.google.com/file/d/1goBMHGwmSMHSNdEREN9ZcTv4B5VSnPrp/view).
Các giá trị màu và kiểu chữ dùng token Vink. Hai Select native và nút Viết có chiều cao tối thiểu
48 px, bán kính pill, với mặt tonal cho Select và filled cho Viết. Ở kho có tác phẩm, nhóm tạo nằm
đầu hàng, sắp xếp căn cuối. Công cụ có thể xuống hàng khi hẹp hoặc tăng cỡ chữ. Chừa 24 px trước
danh sách, dùng nền nhẹ và góc 20 px cho mỗi tác phẩm. Vùng tác phẩm có mô tả riêng tư để công nghệ
hỗ trợ đọc. Lần đầu dùng cùng cặp control, canh giữa cùng minh họa.

Thẻ kết thúc ở nội dung và nút “Xem kiểm duyệt” khi có ngữ cảnh (#810). Nút đứng riêng khỏi
liên kết sửa bản thảo và dùng khiên dấu kiểm nét viền. Từ 07/12/2026 ([R7](../domains/publication/publication-ux-r7.md)), chưa bắt đầu thống kê hiện mắt và “0”, chưa tải được hiện mắt và “—”. Trình đọc màn hình phân biệt cả hai với số đếm đã xác nhận. Tác giả mở bản thảo
để xóa trong Tùy chọn bài viết. [Hợp đồng ngữ cảnh](../domains/writing/author-feedback-implementation.md#ngữ-cảnh-kiểm-duyệt-614)
chỉ ẩn trigger khi đã xác nhận không có ngữ cảnh. Liên kết trực tiếp và sheet theo §5.3.

**Delta R8 — mật độ thẻ (#1011, đề xuất triển khai).** Giữ cây vùng và thứ tự DOM:

```text
Region #draft-results — danh sách, gap token card-gap (8 px)
  Region .vk-author-work — một thẻ nền tonal
    Link .vk-draft-row__link (hoặc nội dung tĩnh nếu không có bản nháp)
      Tên → trạng thái / Cập nhật → số liệu → Bản công khai (khi có)
    Action .vk-desk-review-action — Xem kiểm duyệt (khi có ngữ cảnh)
```

Từ padding dọc `space.4` sang `space.3` (16 → 12 px ở chữ 100%); gap nội dung
và hàng trạng thái khi wrap `space.2` → `space.1` (8 → 4 px), bỏ margin trên trùng
với grid gap của số liệu. Khoảng cách hai thẻ `space.3` → `space.card-gap` (12 → 8 px).
Giữ 24 px trước danh sách, góc 20 px, khoảng ngang, tên và nghĩa các trạng thái/số liệu,
đích liên kết và nút kiểm duyệt riêng. Nút xuống hàng dùng padding cuối `space.3`;
không giảm hit target. Ở container ≤24rem, tên tác phẩm hiện đầy đủ ngay cả khi chưa focus;
ở thẻ rộng giữ hai dòng và mở đầy đủ khi hover/focus như #213. Không đặt chiều cao cố định.
Đối chiếu cùng fixture có thẻ riêng tư, công khai có số liệu, và thẻ chờ duyệt có tên bản
công khai khác tên nháp: đếm thẻ thấy trọn ở 1440×900 sáng/100%, chụp trước/sau ở hai SHA;
kiểm tên tiếng Việt dài, nút và reflow ở 320/390, sáng/tối, 100/200%. Focus/anchor của
#932/#933 và thứ tự Tab không đổi. Chưa có mốc ảnh duyệt riêng cho delta này.

Kiểm ở 320/390/834/1440 px, Light/Dark, 100%/150% và stress 200%. Kiểm Tab, focus, bàn phím native,
vượt ngang và giữ trạng thái khi Search Dock/sheet mở hoặc đóng.

**Delta thanh gợi mở Bàn viết (#1141).** Bỏ hoàn toàn bộ chọn định dạng khỏi Bàn viết và Editor (chỉ dùng Markdown). Khu vực giữa tiêu đề và danh sách đổi sang cây vùng:

```text
Region #drafts — Tác phẩm của bạn
  Region .vk-desk-create — thanh gợi mở toàn chiều rộng (khi ready && !first_use)
    Button #create-draft.vk-desk-prompt — một nút duy nhất gồm Avatar 40px (ẩn khi hẹp) + Câu gợi mở + pill Viết
  Region .vk-draft-controls — trạng thái bên trái, bộ lọc Trạng thái & Sắp xếp căn phải, giảm độ nổi bật
  Region [data-testid=draft-empty] — artwork + giới thiệu + thanh gợi mở (ẩn bộ lọc, chỉ 1 nút #create-draft)
  Region #draft-results — danh sách thẻ tác phẩm (cách bộ lọc 16–20px)
```

- **Thanh gợi mở (`.vk-desk-prompt`):** toàn chiều rộng cột nội dung, cao tối thiểu 72 px trên desktop, nền `surface-container-low`, bo góc 20 px đồng bộ với thẻ tác phẩm, không viền mặc định, không đổ bóng, padding ngang 16 px. Gồm Avatar tài khoản 40 px (ảnh đại diện hiện tại hoặc chữ cái viết tắt; ẩn khi hẹp ≤ 520 px), câu gợi mở (16 px Regular, font sans-serif, màu `on-surface-variant`, tối đa hai dòng ở mobile/chữ 200%), và pill `Viết` (Filled Primary, cao tối thiểu 48 px, icon bút chì 20 px, nhãn `Viết` / `Đang tạo…` / `Viết thêm`).
- **Tương tác một nút duy nhất:** toàn bộ thanh là một `<button type="button" id="create-draft">` duy nhất (không lồng nút/link bên trong), hỗ trợ Tab/Enter/Space với một điểm focus duy nhất, bấm bất kỳ đâu trên thanh đều tạo một bản thảo Markdown mới và mở thẳng Editor, không chèn câu gợi mở vào bản thảo, giữ nguyên luồng đối soát khi mất ACK (`Uncertain`/`Reconciled`).
- **Bộ 20 câu gợi mở:** 4 nhóm (Thường nhật và quan sát 40%, Tâm tư và cảm xúc 20%, Ý tưởng và sáng tác 20%, Suy ngẫm và câu hỏi 20%). Lần đầu vào Bàn viết dùng “Hôm nay bạn muốn ghi lại điều gì?”; các lần truy cập sau chọn ngẫu nhiên theo tỷ lệ nhóm, tránh lặp câu liền trước, ưu tiên câu ngắn trên màn hình hẹp và giữ nguyên câu suốt một lần mở Bàn viết (không tự đổi khi tìm kiếm, lọc hay tải lại).
- **Thanh bộ lọc:** đặt dưới thanh gợi mở khoảng 16 px; bên trái là trạng thái/số kết quả, bên phải là hai bộ chọn `Trạng thái` và `Sắp xếp` với nền dịu (`surface-container-low` + `on-surface-variant`) để giữ thứ tự chú ý `lời mời viết → tác phẩm → công cụ lọc`. Khoảng cách từ bộ lọc đến `#draft-results` là 16–20 px.
- **Trạng thái trống:** giữ artwork và câu giới thiệu hiện tại, đặt thanh gợi mở ngay dưới lời giới thiệu, ẩn bộ lọc, bảo đảm toàn màn hình chỉ có một hành động tạo bài. Kiểm chứng ở 320 px, 1440 px, Light/Dark và phóng chữ 200%.

### 5.5. Hai tab và hàng phẳng Bàn viết

[`VDR-DESK-TABS@r2`](../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml) được duyệt ngày 26/12/2026.
[#1371](https://github.com/loveoverflowcom/vink/issues/1371) giữ cách chia tab, tìm và lọc của
[r1](../decisions/signoffs/writing/VDR-DESK-TABS.r1.toml), thay thẻ và hàng công cụ ở §5.3–§5.4.
Thanh gợi mở, phân trang, phục hồi và quyền vẫn theo §5.1–§5.4.
Xem [hiện trạng triển khai](../domains/writing/writing-desk-design.md#hai-tab-và-hàng-phẳng-bàn-viết).

```text
Region #drafts — Tác phẩm của bạn
  Region .vk-desk-create — thanh gợi mở (§5.4, không đổi)
  Tablist #desk-tabs (aria-label “Loại tác phẩm”) — /desk (Đã đăng, mặc định) | /desk?tab=drafts
    Tab #desk-tab-published — “Đã đăng” + số (tổng của tab, không đổi khi lọc)
    Tab #desk-tab-drafts — “Bản nháp” + số
  Tabpanel #desk-panel (aria-labelledby = tab đang chọn; display: contents trong lưới danh sách)
    Row #draft-tools — Đã đăng: #draft-search (ô luôn hiện, §5.1) · #draft-status · #draft-sort
                       Bản nháp: không có hàng công cụ
    Row trạng thái lọc — “Đang lọc theo …” · Bỏ lọc tên (chỉ Đã đăng) · số kết quả
    Region [data-testid=desk-tab-empty] — tab trống trong khi tab kia có bài: câu ngắn + “Xem N …”
    List #draft-results — các hàng tác phẩm phẳng
```

**Chia tab theo lịch sử công khai.** “Đã đăng” gồm bài đang có bản công khai, bài đã từng công khai
(kể cả khi tác giả chuyển về “Chỉ mình tôi”) và bài bị ẩn sau kiểm duyệt. “Bản nháp” gồm mọi bài còn
hoạt động khác, kể cả bài chưa từng công khai đang chờ duyệt hoặc không được duyệt. Bản sửa chờ duyệt
hay bị từ chối không đưa bài đã đăng sang tab khác. Không có tab thứ ba.

**Tìm, lọc và sắp xếp chỉ ở “Đã đăng”.** Lựa chọn lọc: Mọi trạng thái, Chỉ mình tôi, Chờ duyệt, Không được duyệt,
Đã ẩn. “Bản nháp” luôn xếp theo lần cập nhật mới nhất trước, kể cả khi tải thêm. Quay lại
“Đã đăng” khôi phục từ khoá, bộ lọc và thứ tự đã chọn trong cùng phiên. Tab dùng mẫu WAI tablist: mũi tên trái/phải đổi tab và chọn luôn, Home/End về đầu/cuối, mỗi
tabpanel có `aria-labelledby`. Đổi tab không đổi focus khỏi tablist.

**Hàng phẳng Bàn viết (`VDR-DESK-TABS@r2`, #1371).** Chữ thẳng trên nền `bg-page`, không thẻ, không bo góc,
không bóng; các hàng cách nhau bằng nét 1 px `outline-variant` (hàng đầu không có nét). Số đo và số
liệu đối chiếu ở [work-list-design.md](../domains/discovery/work-list-design.md#bàn-viết).

```text
Row #draft-tools — chỉ ở Đã đăng, gồm viên tìm + cặp nút nối (Trạng thái · Sắp xếp)
List #draft-results — chữ thẳng trên bg-page, không thẻ, không khe giữa các hàng
  Item .vk-draft-row > .vk-author-work[data-review]
    Row .vk-author-work__eyebrow — trạng thái và ngày
    Link .vk-draft-row__link — khi có đích đọc, tên truy cập là nhan đề
      H3 .vk-draft-row__title — Literata 21/600
      P .vk-author-work__excerpt — Literata 15/1,55, tối đa 2 dòng, giữ xuống dòng của thơ (khi có chữ)
    Link|P .vk-author-work__note — dải báo bo 12 px, cao từ 48 px; khi có đích kiểm duyệt thì cả dải là liên kết có mũi tên
    Row .vk-author-work__foot — kéo lên 4 px; nhóm trái: Sửa (cả hai tab) + khiên (chỉ khi không có dải báo liên kết); nhóm phải: số liệu
```

- **Hàng công cụ (`#draft-tools`):** ô tìm `#draft-search` là viên riêng (cao 48 px, bo 24 px, nền `surface-container-high`
  khi sáng / `surface-container-low` khi tối). Cặp nút nối `#draft-status` (góc 24/8/8/24) và `#draft-sort`
  (góc 8/24/24/8, cách nhau 2 px, icon `sort`) dùng nền `surface-container-highest` khi sáng / `surface-container-high` khi tối,
  chữ 13/400 `on-surface`, icon 18 px `on-surface-variant`. Khi lọc trạng thái, `#draft-status` chuyển sang
  `primary-container` / `on-primary-container`. Khi vùng danh sách
  rộng tối đa 480 px, ô tìm chiếm hàng trên và cặp nút chia đều hàng dưới. Từ 300 px trở xuống, ẩn icon đầu nút.
- **Dòng đầu:** giữ nhãn và tone của §5.3 (attn, bad, quiet). Bài đang công khai không có chip (“Đã đăng” chỉ cho
  trình đọc màn hình). Ở “Bản nháp”, nháp riêng thông thường chỉ hiện thời gian. “Bản nháp” dành cho trình đọc màn hình.
  Dòng ngày ở cả hai tab: ngày đăng đầu (“Đăng …”), hoặc ngày tạo (“Tạo …”) khi không có ngày đó, màu chữ chính;
  lần sửa sau mốc ấy (“· Sửa hôm qua”) màu phụ ([quy ước](time-formatting.md)).
  Trong tab này bỏ cả biểu tượng và nhãn “Chưa có bản công khai”. Vẫn hiện trạng thái duyệt và lối xem kiểm duyệt khi có.
- **Số liệu:** đặt ngoài liên kết chính ở mép phải hàng cuối. Cả ba icon (`pen-flight`, `chat-bubble-outline`,
  `visibility-outline`) 20 px, số 14/400 chữ số đều cột, `on-surface-variant`, icon cách số 5 px, các số cách nhau
  14 px. Thiếu chỗ thì xuống dưới và vẫn căn phải. Bàn viết giữ số đầy đủ và “0” (VIEW-12).
- **Dải báo và khiên kiểm duyệt:** dải hiện một câu ngắn — “Bản sửa đang chờ duyệt”, “Không được duyệt” (thêm
  ` · đang đăng “…”` khi tên công khai khác tên nháp) hoặc “Đang ẩn khỏi Khám phá và hồ sơ”; phần giải thích
  (ví dụ “Người đọc vẫn thấy bản đang đăng.”) giữ cho trình đọc màn hình. Khi có ngữ cảnh kiểm duyệt và dải dẫn
  tới `/desk?review=…`, cả dải là liên kết có mũi tên cuối và **bỏ khiên**. Khi có ngữ cảnh nhưng không có dải
  liên kết, giữ khiên 48 × 48 (icon 20 px `primary` ở chính giữa, không nền và không chấm báo; chip hoặc dải đã nói trạng thái). Đóng hộp kiểm duyệt trả tiêu điểm
  về dải hoặc khiên còn lại của cùng bài. Nếu cả hai biến mất thì về `#desk-title`. Khi danh sách tự tải lại ngoài hộp,
  tiêu điểm chuyển theo dải hoặc khiên thay thế, nếu mất cả hai thì về `#draft-list-title`.
- **Hành động Sửa:** nút chữ màu `primary`, cao 48 px, icon 20 px, chữ “Sửa” hiện ở cả “Đã đăng” và “Bản nháp”,
  lùi trái 12 px để icon thẳng mép với nhan đề. Khi thiếu nháp, hàng ghi “Không có bản nháp để sửa” và bỏ nút.
- **Khung chờ:** `DeskLoading` và `draft-scope-loading` dùng `SkeletonShape::WorkRow`.
- Thứ tự Tab: nhan đề → dải báo (nếu là liên kết) → Sửa → khiên (nếu còn). Kiểm ở 320/390/834/1440 px, Light/Dark,
  chữ 100/200%: không tràn ngang.

Phần dùng chung `WorkTitle`, `WorkExcerpt`, `WorkStats` cũng áp cho Khám phá và hồ sơ ở §4, số theo
`VDR-WORK-VIEWS@r6`. Hiện trạng (#1346, #1371, 26/12/2026, [`VDR-DESK-TABS@r2`](../decisions/signoffs/writing/VDR-DESK-TABS.r2.toml)):
Khám phá, Đang theo dõi và Bàn viết Web đã chuyển sang [hàng phẳng](../domains/discovery/work-list-design.md).
Khám phá đặt tác giả bên trái và `PublicWorkStats` biến thể `Quiet` ở mép phải; Bàn viết đặt Sửa/khiên bên trái
và số liệu đầy đủ bên phải. Hồ sơ giữ danh sách phẳng và dùng cùng `PublicWorkStats` biến thể `Quiet` căn mép phải.

## 6. Interaction và kiểm lại theo owner

| Luồng | Lỗi/phục hồi cần kiểm | Owner |
| --- | --- | --- |
| Bàn viết | Đổi phiên/401/403, lỗi trước và sau khi tải, lần tạo mất phản hồi, cursor hết hiệu lực, clear/retry làm gì với focus và query | #408/#411, cùng [registry tác giả](../domains/writing/author-feedback-implementation.md) |
| Khám phá | SSR `/?q=…` ở Tất cả rồi đóng bằng nút/Esc, Back khỏi Reader, chỉ một bộ link có trong Tab/AX, logo + hai nút một hàng ở 320/390 px tại 100%/150%, GET filter và cursor lỗi | #404/#406 và phần còn lại #427 |
| Ô tìm Bàn viết và nút mở tìm Khám phá | Kiểm vị trí theo §5.1, nền khi nghỉ, tên truy cập và focus. Hai theme, 320/390/834/1440, 100%/150% và stress 200% riêng | [#522](https://github.com/loveoverflowcom/vink/issues/522) |
| Shell/cỡ chữ | 320/390/834/1440, cả hai theme, 100/150 theo #413 và stress 200 riêng. Kiểm keyboard, focus và AX đúng bề mặt | #403/#413/#427 |

Ghi kết quả Functional, Geometry, Visual, Accessibility–Responsive và Interaction theo từng
scenario, viewport, theme, app scale, browser zoom và SHA. Source và ảnh lịch sử chưa chứng minh
các mục này tại SHA mới. Chi tiết lý do và câu hỏi còn mở ở [WHY R4](application-layout-rationale.md).

### Tóm tắt danh tính R5 (#605)

Tên hiển thị ở header Tài khoản, hồ sơ, danh sách theo dõi và cụm tác giả dùng tối đa hai
dòng, dấu ba chấm khi tràn. Handle tóm tắt dùng một dòng. Giữ cả tên và handle thật ở DOM,
tên truy cập của liên kết, H1 và title theo ngữ cảnh. Cho phép ngắt chuỗi dài và giữ nguyên
cỡ chữ. Nội dung bài, câu thông báo hoàn chỉnh và form nhập/chỉnh/sao chép giữ nguyên dữ liệu
hiển thị. Header danh sách theo dõi dùng Back **Hồ sơ** (icon-only ở mobile), kế tiếp là H1,
handle, hướng danh sách và các hàng. [Issue #605](https://github.com/loveoverflowcom/vink/issues/605)
