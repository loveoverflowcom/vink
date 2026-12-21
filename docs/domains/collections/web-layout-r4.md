# Bộ sưu tập · LayoutSpec R4

Bàn viết › Bộ sưu tập: danh sách bộ của owner, chi tiết bộ, thêm tác phẩm, Tùy chọn và
xóa. Owner duyệt CHOICE-A..E ngày 10/12/2026 trong [Epic #981](https://github.com/loveoverflowcom/vink/issues/981);
kho quyết định ghi chúng ở [VDR-COLLECTIONS-R4@r1](../../decisions/proposals/collections/VDR-COLLECTIONS-R4.r1.toml)
(`PENDING`, chưa signoff). Delta bỏ duyệt bộ sưu tập ([#1201](https://github.com/loveoverflowcom/vink/issues/1201),
21/12/2026) được ghi ở [VDR-COLLECTIONS-R4@r2](../../decisions/proposals/collections/VDR-COLLECTIONS-R4.r2.toml)
(`PENDING`, chưa signoff). Bố cục và lời từng màn vẫn `DESIGN_PROPOSED`. Trang công khai, Hồ sơ và Reader theo
[LayoutSpec R3.2](web-layout-r3.md). Quyền đọc, vòng đời tác phẩm, thứ tự và lọc thành
viên công khai theo [COL-01–06](README.md). Redesign chỉ đổi trình bày, không đổi luật.

Thiết kế: [canvas Bộ sưu tập · Redesign R4](https://claude.ai/artifact/6ktW13x9ismpXgCvnM4f66)
(Claude Design, riêng tư) · [ảnh review UX gốc](https://drive.google.com/drive/folders/1k5FsirzXc305TeoTqFp6nv_p5lBgMwsZ)
(chụp từ dev `1d3e803c`, đối chiếu mã `673f0639`). Dữ liệu mẫu trên canvas chỉ để xem bố cục.

## Quyết định của owner (10/12/2026)

| ID | Lựa chọn | Artboard | Thay cho |
| --- | --- | --- | --- |
| CHOICE-A | Nút “Tạo bộ” Tonal có dấu cộng bên phải H1, ẩn khi form tạo mở; form thay chỗ trạng thái rỗng | D1, M1, M2 | CTA Outlined của R3.2 (03/12/2026) |
| CHOICE-B | Avatar chữ của bộ hình bán vuông (bo 28%), tông theo ID bộ, phân biệt với avatar người hình tròn | C1, D1, D2 | Không có dấu nhận diện |
| CHOICE-C | Menu neo vào ⋮ cho từng bài và cho Tùy chọn bộ | M3, M4 | Disclosure inline trong hàng và trong trang |
| CHOICE-D | Xác nhận xóa bộ bằng Dialog | M5 | Khối xác nhận inline trong Tùy chọn |
| CHOICE-E | Thêm tác phẩm bằng Dialog, bottom sheet trên mobile, có tìm và “Gần đây”; đóng bằng X, tách khỏi nút + từng hàng | D4, M6 | Picker inline có pager ‹ › |

## Vùng và luồng

| Vùng | Bề mặt, thứ tự đọc và hành động | State |
| --- | --- | --- |
| OWNER/INDEX | BackLink “Bàn viết”, H1 “Bộ sưu tập” (đích focus sau khi xóa) và “Tạo bộ” Tonal. Mỗi hàng là một link mở `?bo=<id>`: avatar bộ 36 px decorative, tên, mô tả nếu có. Back/Forward trả về đúng hàng và vị trí cuộn. Form tạo (Tên, Mô tả, “Tạo bộ” Filled, “Hủy” Text) thay chỗ trạng thái rỗng; Hủy trả focus về “Tạo bộ”. H1 giữ đúng màu mực khi đổi theme. | loading, rỗng, có bộ, lỗi đọc, cursor cũ, đang tạo |
| DETAIL | “Về Bộ sưu tập”, rồi hàng đầu trang: avatar bộ 40 px, H1 tên bộ (focus khi mở), icon Sửa và ⋮ Tùy chọn. Mô tả nếu có. Dòng phụ “N tác phẩm · Chỉ mình tôi” hoặc “N tác phẩm · Công khai” (không còn chip duyệt, cập nhật theo #1201). | loaded, lỗi đọc, không còn khả dụng |
| EDIT | Sửa mở form tại chỗ, focus vào tên; “Lưu tên và mô tả” Filled, “Hủy” Text trả focus về Sửa. Trường chỉ đọc khi đang ghi, giữ giá trị và IME qua lỗi. Sửa hợp lệ giữ nguyên quyền đọc và hiện ngay. Lỗi `422` theo trường (`name`/`description`) hiện ngay tại trường tương ứng. Rời trang khi đang sửa thì giữ lại và nhắc lưu hoặc hủy. | dirty, validation, pending, lỗi ghi |
| MEMBERS | H2 “Tác phẩm” cỡ tiêu đề mục, “Thêm tác phẩm” Tonal cùng hàng. Danh sách có số thứ tự, 12 bài/trang: grip kéo thả, tên chữ thường, ⋮ “Thao tác · <tên>” mở Menu: Lên, Xuống, ngăn cách, “Bỏ khỏi bộ” (danger). Hàng đang kéo tô tonal, viền nét đứt, tên thêm “· đang kéo”. Escape hoặc chọn mục trả focus về ⋮; bỏ khỏi bộ thì focus sang ⋮ của hàng thế chỗ hoặc H2. Xung đột thứ tự hiện thông báo tonal “Thứ tự đã đổi ở nơi khác. Danh sách đã cập nhật.” giữa H2 và danh sách, sau khi đọc lại thành công; Đóng trả focus về H2. | rỗng, đầu/cuối disabled, qua biên trang theo mục vừa chuyển, pending khóa mọi mục, xung đột |
| PICKER/ADD | “Thêm tác phẩm” mở Dialog “Thêm vào bộ” 35rem, focus vào tiêu đề; dưới 760 px là bottom sheet cao 85% có tay nắm. Mỗi lần mở bắt đầu lại ở “Gần đây”. Ô “Tìm tác phẩm của bạn” tìm theo `q`, chờ 300 ms và chờ hết IME. Ô trống là “Gần đây” (`sort=recent`, tác phẩm của owner theo ngày, không phải gợi ý); có chữ là “Kết quả”. Mỗi hàng có + Tonal 44 px “Thêm · <tên>”; App xác nhận thì thành ✓ “Đã thêm” và giữ focus ở hàng; bài đã trong bộ là ✓ “Đã trong bộ”. “Xem thêm” nối trang theo cursor và focus vào hàng mới đầu tiên. Đóng bằng X, Escape, bấm ngoài hoặc vuốt sheet xuống; focus về “Thêm tác phẩm”. | Gần đây, kết quả, rỗng theo trường hợp, lỗi đọc, đang ghi khóa mọi hàng, mất ACK |
| OPTIONS | ⋮ “Tùy chọn bộ sưu tập” mở Menu neo, nền tonal khi mở. Thứ tự (#1201): “Chuyển sang Công khai” (icon public) khi đang riêng tư hoặc “Chuyển về Chỉ mình tôi” (icon khóa) khi đang công khai; ngăn cách; “Xóa bộ sưu tập…” (icon thùng rác, tone error). Đang ghi, đang đọc lại, có lỗi đọc hoặc form sửa đang mở thì mọi mục disabled nhưng vẫn hiện. Escape trả focus về ⋮. “Xóa bộ sưu tập…” mở alertdialog có ô icon thùng rác tông error container trên tiêu đề “Xóa “<tên>”?” với câu “Bộ và thứ tự bị xóa. N tác phẩm vẫn còn trên Bàn viết.” (bộ trống: “Bộ chưa có tác phẩm nào.”), “Hủy” Text rồi “Xóa bộ” nền error. Focus đầu vào Hủy; Escape, Hủy và Back đóng và trả focus về ⋮. Xóa xong về danh sách, focus H1. | riêng tư, công khai, khóa, Dialog mở, đang xóa, mất ACK |
| FEEDBACK | Snackbar cố định ở đáy cột 48rem: cách đáy 1.5rem trên desktop, 1rem trên thanh điều hướng mobile; control đang focus không bị che. Câu theo thao tác App xác nhận: Đã tạo bộ sưu tập · Đã lưu tên và mô tả · Đã đổi thứ tự · Đã thêm vào bộ · Đã bỏ khỏi bộ · Đã chuyển sang Công khai · Đã chuyển về Chỉ mình tôi · Đã xóa bộ sưu tập. Với đổi quyền, snackbar chỉ hiện sau khi đọc lại detail xác nhận quyền hiện tại; nếu lệnh trước đã bị thao tác mới hơn vượt qua thì nêu đúng trạng thái hiện tại. Receipt không đổi gì (khi detail khớp) nói “Bộ sưu tập đã ở trạng thái yêu cầu.”. Mở form tạo, form sửa hoặc Dialog thì xóa thông báo cũ; Dialog đang mở thì không có snackbar sau scrim. Lỗi đọc dùng ReadFailure với Thử lại; cursor cũ có “Về trang đầu”. Lỗi ghi ở cạnh thao tác; chưa rõ ACK có “Thử lại thao tác” gửi lại cùng intent, khóa và payload, trong Dialog nếu lệnh xuất phát từ Dialog. Đang ghi thì Dialog không đóng ngầm. | waiting, retry, conflict, destructive confirm |

## Bất biến

Một cột tối đa 48rem, kể cả tablet; trang không bọc card, hàng yên để nhan đề dễ đọc. Chữ
Be Vietnam Pro, màu Lavender qua token. Mọi action ≥ 44 CSS px ở cả hai trục; mục Menu
48 px. 320/390/834/1280 px, hai theme, chữ 100/150/200%: 0 px tràn ngang (dung sai 1 px);
Menu không ra khỏi viewport và lật lên khi sát thanh điều hướng. Tương phản 4,5:1 cho chữ,
3:1 cho focus-visible và control. Thứ tự nguồn phục vụ Tab, focus-visible, touch và giảm
chuyển động; giữ IME, focus và Back. Chỉ App xác nhận mới đổi thứ tự; lệnh đang chờ khóa
mọi mutation. Không gán mô tả, ngày hay bìa cho thành viên; danh sách owner chỉ có tên và
mô tả.

## Lát triển khai

| Lát | Kết quả | PR · commit trên `develop` |
| --- | --- | --- |
| [#982](https://github.com/loveoverflowcom/vink/issues/982) | Menu neo vào ⋮ (UI System) | [#993](https://github.com/loveoverflowcom/vink/pull/993) · `fe5900bd` |
| [#983](https://github.com/loveoverflowcom/vink/issues/983) | Avatar chữ bán vuông cho bộ (UI System) | [#994](https://github.com/loveoverflowcom/vink/pull/994) · `433b1465` |
| [#984](https://github.com/loveoverflowcom/vink/issues/984) | Tiêu đề “Bộ sưu tập” giữ màu khi đổi theme | [#997](https://github.com/loveoverflowcom/vink/pull/997) · `39e1a8fc` |
| [#985](https://github.com/loveoverflowcom/vink/issues/985) | Form tạo thay chỗ trạng thái rỗng, nút tạo Tonal | [#996](https://github.com/loveoverflowcom/vink/pull/996) · `719ff562` |
| [#986](https://github.com/loveoverflowcom/vink/issues/986) | Snackbar cố định, câu theo từng thao tác | [#995](https://github.com/loveoverflowcom/vink/pull/995) · `d5dde9fd` |
| [#987](https://github.com/loveoverflowcom/vink/issues/987) | Phân cấp lại trang chi tiết | [#998](https://github.com/loveoverflowcom/vink/pull/998) · `5ec4881f` |
| [#988](https://github.com/loveoverflowcom/vink/issues/988) | Thêm tác phẩm bằng Dialog/bottom sheet có tìm và Gần đây | [#1004](https://github.com/loveoverflowcom/vink/pull/1004) · `0b05349f` |
| [#989](https://github.com/loveoverflowcom/vink/issues/989) | Menu từng bài, báo xung đột thứ tự cạnh danh sách | [#1005](https://github.com/loveoverflowcom/vink/pull/1005) · `235e5c85` |
| [#990](https://github.com/loveoverflowcom/vink/issues/990) | Menu Tùy chọn bộ, xác nhận xóa bằng Dialog | [#1016](https://github.com/loveoverflowcom/vink/pull/1016) · `a62834b1` |

Smoke `cargo xtask verify web --scenario collections` kiểm các vùng trên với App, Identity
và PostgreSQL scratch: bố cục 320/390/1280 × sáng/tối × 100/200%, focus, Menu, Dialog và
mất ACK. Kết quả từng lần chạy nằm trong PR của lát.

## Mốc trước redesign

R4 đầu tiên ([#854](https://github.com/loveoverflowcom/vink/issues/854), nền `fdcc5d4b`) chọn
danh sách và chi tiết trên cùng route Bàn viết với tham số bộ, form sửa tại chỗ, disclosure
Tùy chọn, xác nhận xóa riêng và CTA Outlined kế thừa R3.2. Redesign #981 giữ route và form
sửa, thay ba phần còn lại bằng CHOICE-A, C, D và E.
[Bản thiết kế #854 và ảnh Light/Dark trên Drive](https://drive.google.com/file/d/1NQOIjXHWp31vjI_rTemXVS5RH9X4e46I/view).
