# LayoutSpec R2 · Ảnh giữa các đoạn văn

[WR-08 và vòng đời ảnh](editor-images.md) · [Editor hiện hành](editor-layout.md)
· [Lưu nháp](unified-save-design.md) · [Nghiệm thu Web #1223](https://github.com/loveoverflowcom/vink/issues/1223).

`DESIGN_PROPOSED` · `NO_APPROVED_REFERENCE` · `PARTIAL`. Khung ảnh đang chạy thử theo R1 trong
[Editor](editor-images.md#chèn-ảnh-trong-editor-1219). Bảo vệ rời trang và `#draft-read-content` cũng có ở
[bản thử](editor-images.md#khôi-phục-rời-trang-và-mở-lại-1220). Giao diện của các phần này chưa làm theo R2. Màn duyệt đã có bản thử #1221. Reader có bản thử [#1222](editor-images.md#đọc-ảnh-công-khai-1222). R2 giữ hướng chủ sản phẩm đã
chọn là ảnh nằm trong mạch viết, và giữ mọi quy tắc nhập ảnh của R1. R2 đổi khung ảnh, hộp thoại rời trang, và đặc tả chi tiết
màn duyệt và Reader. Mock R2 chưa vào kho thiết kế trên Drive. Tên, thơ và ảnh trong cây là mẫu.

**Hai lựa chọn chủ sản phẩm đã chốt ngày 23/12/2026.** Phần còn lại của R2 vẫn là đề xuất.

| Điểm | Đã chốt | Hệ quả |
| --- | --- | --- |
| `CHOICE-01` Mô tả có hiện dưới ảnh không | Không. Mô tả chỉ dành cho trình đọc màn hình | Trường nhập nói rõ điều đó. Muốn có chú thích dưới ảnh thì cần một trường riêng và quyết định mới |
| `CHOICE-02` Reader có chạm để phóng ảnh không | Chưa làm ở bản đầu | Người đọc vẫn chụm để phóng được. Riêng Ctrl + hầu như không làm to ảnh dọc, vì trần chiều cao tính theo màn hình |

Ảnh bìa và album nằm ngoài [#1212](https://github.com/loveoverflowcom/vink/issues/1212).

## Tác vụ và thứ tự đọc

Tác giả đặt ảnh dưới một khổ thơ rồi gõ khổ tiếp. Trong lúc chờ, việc chính vẫn là viết.
Giữ một EditorView, thanh công cụ chữ và đường lưu hiện có. Không mở hộp thoại khi dán,
không đưa ảnh về cuối bài, không gom album. Ảnh đã xong chỉ còn là ảnh, nút hiện khi tác giả
tìm tới. Hành động phục hồi nằm bên ảnh cần sửa và luôn hiện.

```text
Screen #editor — /desk/new hoặc /desk/:id
  Region #editor-toolbar
    Region #save-slot — “1 ảnh chưa tải được” · Xem ảnh lỗi
  Region #editor-paper
    Row #format-tools
      Action #image-entry — Chèn ảnh
    Region #body — một luồng chữ và ảnh
      Text — “Mưa vừa tạnh bên thềm.”
      Region #image-slot — lặp theo thứ tự trong bài, một khung từ lúc chờ tới khi xong
        Image #image-preview — căn giữa, đúng tỷ lệ, không phóng lớn
          Row #image-progress — nổi góc trái dưới khi đang chuẩn bị hoặc tải · Hủy
          Row #image-actions — nổi góc phải dưới khi rê, chạm hoặc focus
            Action — Thêm mô tả hoặc Sửa mô tả
            Action — Bỏ ảnh, biểu tượng thùng rác
        Row #image-recovery — dưới ảnh, chỉ khi lỗi · Thử lại · Bỏ ảnh
        Region #image-alt — dưới ảnh, chỉ khi đang sửa mô tả · Xong
      Text — “Tôi đi qua con ngõ cũ.”
  Region #work-options
    Text — “Còn ảnh chưa lưu.” và lối đến ảnh, khi còn ảnh chưa lưu
    Text — “Còn ảnh chưa lưu.” · Đến ảnh cần xử lý
  Dialog #leave-editor — nói đúng phần sẽ mất
Screen #draft-read-content — ảnh của bản nháp đã lưu, chỉ chủ bài
Screen #review-case — Admin, đúng bản gửi đang xét
  Region #work-snapshot — chuyển Bản đọc / Nguồn
    Region #review-image — lặp: ảnh · “Ảnh 2/3” · mô tả của tác giả · Xem lớn
  Region #case-decision
    Text #image-readiness — “Đã tải 2/3 ảnh” · Đến ảnh 2
    Choice — Công khai bản gửi này, mờ tới khi tải đủ ảnh
    Choice — Không công khai bản gửi này, luôn chọn được
  Dialog #review-viewer — ảnh lớn · Ảnh trước · Ảnh sau · Đóng
Screen #reader-images — ảnh thuộc bản công khai, theo thứ tự nguồn
```

Giữ nút Chèn ảnh trong nhóm công cụ của tài liệu, có tên truy cập ngay cả khi chỉ hiện
biểu tượng. Khi thiếu chỗ, cho truy cập qua mục Thêm của nhóm công cụ hoặc hàng tiếp theo.
Không thu nhỏ vùng chạm để nhét thêm nút. Trên điện thoại, chọn ảnh được bằng một tay,
không phụ thuộc kéo thả hay clipboard ảnh.

## Kích thước và nền, chung cho mọi màn

Editor, màn xem nháp, Reader và Admin dùng cùng một quy tắc, để tác giả và Staff thấy đúng cỡ ảnh mà người đọc sẽ thấy.

| Thuộc tính | Quy tắc |
| --- | --- |
| Chiều rộng | Tối đa bằng cột chữ 672px. Ảnh đầy cột thẳng lề với chữ ở cả hai bên |
| Chiều cao | Tối đa `clamp(320px, 65svh, 720px)`. Dùng `svh` để ảnh không đổi cỡ khi thanh địa chỉ trên điện thoại co lại |
| Tỷ lệ | Giữ nguyên, không cắt, không méo. Một công thức cho cả ảnh ngang và dọc |
| Ảnh nhỏ | Giữ cỡ gốc, căn giữa. Riêng ảnh có chiều rộng gốc từ 90% cột chữ thì kéo cho chạm lề, tức phóng nhiều nhất 1,11 lần, rồi vẫn theo trần chiều cao |
| Khoảng cách | Trên và dưới ảnh bằng nhau, theo khoảng cách đoạn của từng màn. Không cộng dồn, không tách riêng thơ và văn xuôi |
| Hình thức | Bo góc theo token hiện có. Không viền, không bóng, không thẻ nền |
| Nền lót | `#fffaff` khi giao diện sáng, `#e3d8ec` khi giao diện tối. Reader dùng vai trò `color.picture-matte` |

Nền lót giúp nét đen trên nền trong suốt vẫn thấy khi giao diện tối mà không chói. Ảnh không trong suốt che hết nền lót nên giữ
nguyên màu. Không áp bộ lọc giảm sáng lên ảnh của tác giả. App không cần báo ảnh có nền trong suốt.

Cỡ do tác giả chọn, như ảnh thụt lề hoặc hình điểm xuyết, nằm ngoài R2. Nguồn Markdown chưa có chỗ lưu lựa chọn đó.

## Khung ảnh trong Editor

- **Giữ chỗ.** Tỷ lệ lấy từ kích thước và chiều xoay ở phần đầu tệp, nên khung có đúng chỗ trước khi giải mã xong. Chuyển từ
  chờ sang xong không đổi chiều cao khung và không đẩy dòng chữ bên dưới.
- **Nút trên ảnh.** Một viên nền `surface-container-highest`, không viền, không bóng. Nút ẩn vẫn nằm trong thứ tự Tab và hiện khi
  nhận focus. Trên màn cảm ứng, lần chạm đầu chỉ làm nút hiện, không kích hoạt nút đang ẩn. Khi ảnh hẹp hơn 280px,
  viên nút căn giữa ảnh và chỉ còn biểu tượng, giữ nguyên tên truy cập.
- **Đang chờ.** Ảnh giảm độ đậm còn 70% vì chưa vào bài. Chữ trạng thái và Hủy nằm trên nền đặc của viên, không giảm theo ảnh.
- **Đang chọn.** Vòng `focus` 3px cách ảnh 2px. Vòng không làm đổi kích thước khung.

## Hành vi tương tác

| Thao tác | Kết quả và phục hồi |
| --- | --- |
| Dán hoặc thả | Dán ở vùng chọn, thả tại điểm thả. Chỉ xử lý phần đã nhận diện, giữ chữ đúng một lần khi clipboard có cả chữ và ảnh. Dán chữ thường, nhận xét và mã ví dụ giữ hành vi cũ. Không tải tài nguyên từ HTML hay URL ngoài. |
| Chọn tệp | Ghi nhận vùng chọn trước khi mở hộp chọn của hệ thống. Hủy không sửa bài. Khi trở lại đúng Editor, khôi phục vị trí theo thay đổi hiện tại. Không giành lại focus nếu người dùng đã chuyển nơi khác. |
| Gõ tiếp | Đặt chỗ ngay, giữ thứ tự nhiều ảnh cùng lượt dù phản hồi về ngược. Theo dõi vị trí qua mọi lần sửa. Chỉ thêm khoảng cách cần thiết để tách ảnh, giữ ngắt dòng, khoảng trắng, H1, dấu và cấu trúc khổ thơ. Không xóa vùng chữ được chọn chỉ vì tải thất bại. |
| Đang gõ dấu | Trì hoãn thay nguồn và thay vùng đang soạn đến khi kết thúc composition. Không remount khi nháp 0 thành 1, đổi theme hoặc resize. Không chiếm Enter hay phím mũi tên của IME. |
| Chỉnh mô tả | Hiện trường một dòng dưới ảnh, có nhãn “Mô tả ảnh” và dòng “Dành cho người dùng trình đọc màn hình, không hiện dưới ảnh.” Nút **Xong** hoặc Enter sau khi kết thúc IME xác nhận, Escape hủy và giữ bản trước. Trả focus về nút hoặc vị trí ảnh. Escape dấu Markdown trong mô tả. Không dùng tên tệp hay ID làm mô tả. |
| Xóa và hoàn tác | Cho hủy từng ảnh chờ và xóa ảnh đã chèn bằng bàn phím. Một lần hoàn tác không xóa phần đã gõ thêm sau thao tác khác. Bỏ ảnh hủy đúng lượt. Redo ảnh đã có ID hợp lệ không tải trùng. Kết quả muộn không hồi sinh ảnh đã bỏ. |
| Rời bài | Back, điều hướng nội bộ và đóng tab dùng cơ chế bảo vệ sẵn có trong giới hạn của trình duyệt. Hộp thoại theo [ba trường hợp](#rời-trang). Nếu bỏ thay đổi, hủy lượt, thu hồi URL xem trước. Không đặt focus lại trang cũ khi đã đi. |

## Trạng thái nhìn thấy

| Tình huống | Câu chữ và hành động đề xuất |
| --- | --- |
| Bài mới chỉ có ảnh | “Thêm tiêu đề hoặc vài chữ để lưu ảnh.” Giữ tại máy, cho bỏ. Không tạo nháp trống. |
| Đọc và nén | Giữ khung đúng tỷ lệ, hiện “Đang chuẩn bị ảnh…” và **Hủy** trên khung. Hiện bản xem trước khi có thể. |
| Đang tải | “Đang tải ảnh 2/3…” và **Hủy** trên ảnh. Chỉ hiển thị phần trăm khi đo được. Không hiện ba thông báo nổi. |
| Đã nhận ID, chưa lưu vào nháp | Giữ hình và vị trí. Tự lưu bình thường yên lặng. Khi mở chi tiết hoặc chờ kéo dài, hiện “Ảnh chưa được lưu vào bản nháp.” |
| Lỗi mạng hoặc chưa rõ kết quả | “Chưa tải được ảnh này.” **Thử lại** đối soát đúng lượt. **Bỏ ảnh** giữ nguyên chữ. Phần còn lại tiếp tục tự lưu. `#save-slot` hiện “1 ảnh chưa tải được” và **Xem ảnh lỗi**, xếp sau lỗi lưu chữ. |
| Sai định dạng hoặc quá lớn | Khung thấp, không giữ chỗ cho ảnh. Nêu loại được nhận hoặc giới hạn thật từ chính sách. Cho **Chọn ảnh khác** hoặc **Bỏ ảnh**. Không lặp lại thao tác chắc chắn thất bại. |
| Máy chủ không nhận tham chiếu | “Ảnh “Hiên nhà sau mưa” không dùng được trong bài. Bỏ ảnh để lưu tiếp.” và **Bỏ ảnh**. Không có mô tả thì ghi “Ảnh này”. Chữ giữ nguyên. Khi rời trang, cho **Ở lại viết** để sửa hoặc **Bỏ thay đổi**. |
| Mở lại nháp, đang đọc ảnh | Khung theo tỷ lệ máy chủ cấp, “Đang mở ảnh…”. Không hiện mã `vink-media`. |
| Mở lại nháp, chưa xem được ảnh | Giữ khung và mô tả, “Chưa xem được ảnh. Ảnh vẫn còn trong bản nháp.” với **Thử lại** và **Bỏ ảnh**. Không dùng câu của lỗi tải lên, vì ở đây ảnh đã lưu. |
| Xung đột hoặc mất phiên | Giữ chữ và ảnh chưa xác nhận trong phiên phù hợp. Dùng luồng đăng nhập lại hoặc giải quyết xung đột của nháp. Không tự lưu đè hay chuyển ảnh sang tài khoản mới. |
| Muốn gửi khi còn ảnh chờ hoặc lỗi | Bảng Tùy chọn ghi “Còn ảnh chưa lưu.” kèm **Đến ảnh cần xử lý**. Bấm **Lưu và gửi duyệt** thì lưu nháp, đến ảnh cần xử lý và không gửi. Không âm thầm gửi thiếu ảnh hoặc bỏ qua lần xác nhận nháp. |
| Đã lưu đúng phiên bản | Bỏ trạng thái chờ, giữ ảnh. Không thêm dấu tích, nhãn đã lưu hoặc toast. |

**Phân biệt Lưu và Gửi duyệt.** Cho lưu phần chữ và tham chiếu đã sẵn sàng dù một ảnh
khác đang lỗi. Tính cả ảnh chưa xong khi quyết định rời trang. Không hứa khôi phục ảnh
chưa gửi nếu tác giả tải lại hoặc đóng tiến trình. Nếu phiên bản nhận phản hồi đã cũ,
vẫn bảo vệ lần sửa mới.

### Rời trang

`#leave-editor` giữ thành phần hộp thoại hiện có. Nút chính luôn là lối không làm mất gì.

| Trường hợp | Tiêu đề và nội dung | Hành động |
| --- | --- | --- |
| Chữ đã lưu, còn ảnh | “Còn ảnh chưa lưu” · “Chữ đã lưu. Rời đi sẽ mất 2 ảnh chưa lưu.” | **Ở lại viết** · Bỏ ảnh và rời đi |
| Cả chữ và ảnh chưa lưu | “Lưu trước khi rời đi?” · “Chữ mới và 2 ảnh chưa lưu. Lưu chữ không giữ được 2 ảnh này.” | **Lưu chữ** · Bỏ thay đổi |
| Ảnh lưu xong khi hộp thoại đang mở | “Ảnh đã lưu xong” · “Bài không còn phần nào chưa lưu.” | **Rời đi** · Ở lại viết |

Ở trường hợp hai, nút ghi **Lưu chữ** thay vì “Lưu và rời đi”, vì lưu xong trang vẫn ở lại và hộp thoại chuyển sang
trường hợp một. Ở trường hợp ba, không tự rời trang và không chuyển focus. Khi hẹp, nút xếp dọc, nút chính ở trên.

## Khi đọc và duyệt

**Màn xem nháp và bản chỉ đọc.** Đọc lại ảnh từ App. Hình xem trước còn ở bộ nhớ không chứng minh đã lưu. Editor cho truy cập
nguồn Markdown để sửa bằng bàn phím.

**Reader.** Giữ chỗ theo tỷ lệ máy chủ cấp. Không tạo dòng thừa trong thơ. Mất mạng thì giữ khung và mô tả, hiện “Chưa tải được ảnh này.” và **Thử lại**.
Mất quyền thì bỏ cả khung, byte và mô tả theo quyền mới, không để lại chỗ trống có tên ảnh.

**Reader trên Android và iOS (#1224).** Cùng khung, cùng câu và cùng nút với Reader Web, `1dp` ứng với `1px`. Chi tiết ở
[LayoutSpec Mobile Reader](../public-reading/design.md#ảnh-giữa-các-đoạn-1224).

**Admin.** Staff đọc đúng bản gửi đang xét, ảnh nằm giữa các đoạn.

- `#work-snapshot` mở ở **Bản đọc**. **Nguồn** giữ Markdown nguyên văn như màn hiện tại. Chuyển qua lại không làm mất lựa chọn quyết định.
- Dưới mỗi ảnh ghi “Ảnh 2/3” và “Mô tả: …”, hoặc “Tác giả chưa viết mô tả”. Staff cần thấy mô tả vì nó cũng là nội dung sẽ công khai.
- Ảnh lỗi giữ khung đúng tỷ lệ, có số thứ tự, “Chưa tải được ảnh 2.” và **Thử lại**.
- Chưa tải đủ ảnh thì chỉ mờ **Công khai bản gửi này**, kèm “Cần tải đủ ảnh trước khi công khai.” Không công khai, Trả ca và
  Chuyển cấp Admin vẫn dùng được. Đếm ảnh đã tải, không suy ra Staff đã xem. App vẫn phải tự kiểm khi ghi quyết định.
- Trong thử nghiệm #1222, tải đủ ảnh của bản gửi mới có thể chọn **Công khai bản gửi này**.
  **Đảo quyết định** của phản đối vẫn mờ. Ghi rõ “Chưa hỗ trợ đảo quyết định cho bản có ảnh.”
  Khi chuyển thẳng đến người duyệt, ghi “Bản có ảnh được chuyển thẳng đến người duyệt.” Bản gửi của tác giả dùng
  cùng vị trí ảnh và Thử lại như bản chỉ đọc, không có công cụ Staff. Trên màn phản đối, ảnh dùng quyền riêng của hồ sơ mở.
- Khi bộ đánh giá chỉ đọc chữ, thẻ của nó ghi “Chỉ xét phần chữ, chưa xét 3 ảnh trong bản gửi.”
- `#review-viewer` phủ toàn màn. Phím trái và phải đổi ảnh, Escape đóng và trả focus về nút **Xem lớn** đã mở. Ảnh đầu và ảnh cuối mờ nút tương ứng.
- Khi hẹp, thẻ quyết định nằm sau nội dung. Nội dung riêng không rơi sang màn công khai.

**Mô tả.** Là văn bản thay thế, tránh đọc lặp như chú thích. Ảnh chưa có mô tả có tên trung tính “Ảnh” trong vùng đọc. Nút thao tác
phân biệt theo vị trí, ví dụ “Thử lại ảnh 2”.

## Màn hẹp, trợ năng và phép kiểm

Kế thừa [mật độ và vùng chạm](../../../packages/ui-system/shared/components.md) và
[token](../../../packages/ui-system/shared/tokens.json). Vùng chạm gọn tối thiểu 44 × 44 CSS px,
thông thường 48 × 48. Màu nền, chữ và lỗi dùng vai trò ngữ nghĩa sáng/tối. Lỗi có chữ.
Khi hẹp, xuống hàng hành động trước khi cắt nhãn. Không để bàn phím ảo hay thanh thao tác
che dòng gõ. Có focus nhìn thấy, Tab đến từng hành động, Escape hủy đúng lớp. Thông báo
trợ năng gọn khi đổi trạng thái cần xử lý, không đọc từng phần trăm. Với giảm chuyển động,
giữ trạng thái tĩnh, không phóng ảnh, lướt cuộn hay nhấp nháy.

1. Cùng một bài mẫu, dán ba ảnh giữa hai khổ, tiếp tục gõ ở phía dưới và sửa đầu bài.
   Cho ảnh thứ ba xong trước, ảnh hai lỗi, hủy ảnh đầu ngay trước khi phản hồi về.
   Thử lại ảnh hai, sửa mô tả có dấu ngoặc, lưu và mở lại. Đối chiếu thứ tự 2 rồi 3,
   số lần gửi, chữ nguyên văn, ngắt khổ, vị trí gõ và danh sách ID thực trong nháp.
2. Thử dán chữ từ Docs, dán hỗn hợp, drop khi chọn chữ, undo/redo, ảnh lớn trên máy
   ít RAM, mất mạng, hai tab, chuyển tài khoản, rời trang, đổi theme và quay lại.
   Kiểm **không** xuất hiện thanh cuộn ngang toàn trang hoặc tự chuyển focus khi ảnh về.
3. Kiểm ở 320, 390, 1280 × 720 và từ 1.024 CSS px, chữ 100% và 200%, sáng/tối. Ở 1280 × 720, ảnh dọc 2:3 phải còn chỗ cho ít nhất
   bốn dòng thơ. Thử ảnh rộng 360px, 620px và nét mực trên nền trong suốt, so cỡ ảnh giữa Editor, Admin và Reader. Dùng bàn phím,
   cảm ứng, trình đọc màn hình và IME tiếng Việt thật. Ghi riêng tình huống mô phỏng.
   So vị trí dòng đang đọc và chiều cao khung trước/sau khi byte ảnh vào vùng giữ chỗ và độ trễ gõ khi
   dán bốn ảnh với cùng bài không tải ảnh. Ghi thiết bị, bộ ảnh và kết quả quan sát.
4. So cùng bản ở Editor, xem nháp, bản gửi, Staff và Reader. Thay A bằng B trong nháp rồi
   rút bài, kiểm cả URL ảnh cũ. Ở Staff, cho một ảnh lỗi rồi kiểm từng lựa chọn quyết định trước và sau khi tải lại. Lưu kết quả theo [mốc Web](https://github.com/loveoverflowcom/vink/issues/1223).
   Nghiệm thu bố cục native theo host thực tế sau mốc này.

## Phần việc

| Phần | Issue |
| --- | --- |
| Khung ảnh, sửa mô tả, trạng thái mở lại, `#save-slot`, hộp thoại rời trang | Một lát giao diện riêng sau [#1220](https://github.com/loveoverflowcom/vink/issues/1220), trước khi bật cho tác giả |
| `#work-snapshot`, `#case-decision`, `#review-viewer` | [#1221](https://github.com/loveoverflowcom/vink/issues/1221) |
| `#reader-images` | [#1222](https://github.com/loveoverflowcom/vink/issues/1222), CMP [#1224](https://github.com/loveoverflowcom/vink/issues/1224) |
| Đối chiếu tổng hợp | [#1223](https://github.com/loveoverflowcom/vink/issues/1223) |
