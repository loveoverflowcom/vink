# LayoutSpec R1 · Ảnh giữa các đoạn văn

[WR-08 và vòng đời ảnh](editor-images.md) · [Editor hiện hành](editor-layout.md)
· [Lưu nháp](unified-save-design.md) · [Nghiệm thu Web #1223](https://github.com/loveoverflowcom/vink/issues/1223).

`DESIGN_PROPOSED` · `NO_APPROVED_REFERENCE` · `PARTIAL`. Vùng `#image-entry` và `#image-slot` đã có
trong Editor ở [bản thử](editor-images.md#chèn-ảnh-trong-editor-1219). Bảo vệ rời trang và `#draft-read-content` có ở
[bản thử](editor-images.md#khôi-phục-rời-trang-và-mở-lại-1220). Màn duyệt và đọc công khai chưa có. Hướng chủ sản phẩm chọn là
ảnh nằm trong mạch viết. Cây dưới đây mô tả phần thay đổi trên Web. Nhãn vùng mới dùng
để đối chiếu thiết kế. Nội dung và trạng thái là mẫu. Chưa có ảnh chụp triển khai được duyệt.

## Tác vụ và thứ tự đọc

Tác giả đặt ảnh dưới một khổ thơ rồi gõ khổ tiếp. Trong lúc chờ, việc chính vẫn là viết.
Giữ một EditorView, thanh công cụ chữ và đường lưu hiện có. Không mở hộp thoại khi dán,
không đưa ảnh về cuối bài, không gom album. Hành động phục hồi nằm bên ảnh cần sửa.

```text
Screen #editor — /desk/new hoặc /desk/:id
  Region #editor-heading — về Bàn viết và quản lý tác phẩm
  Region #editor-toolbar
    Region #save-slot — trạng thái chung khi cần tác giả xử lý
  Region #editor-paper
    Row #format-tools — công cụ soạn hiện có
      Action #image-entry — Chèn ảnh
    Region #body — một luồng chữ và ảnh
      Text — “Mưa vừa tạnh bên thềm.”
      Region #image-slot — lặp theo thứ tự trong bài
        Image #image-preview — xem trước đúng tỷ lệ hoặc vùng giữ chỗ
        Region #image-state — tiến độ hoặc lỗi gắn với ảnh
        Row #image-recovery — Hủy / Thử lại / Bỏ ảnh theo trạng thái
        Action #image-alt — Thêm mô tả ảnh hoặc Sửa mô tả ảnh
      Text — “Tôi đi qua con ngõ cũ.”
  Region #work-options — gửi duyệt khi đủ điều kiện
Screen #draft-read-content — ảnh của bản nháp đã lưu, chỉ chủ bài
Screen #review-images — ảnh trong ngữ cảnh đúng bản gửi, theo quyền của mỗi màn
Screen #reader-images — ảnh thuộc bản công khai, theo thứ tự nguồn
```

Giữ nút Chèn ảnh trong nhóm công cụ của tài liệu, có tên truy cập ngay cả khi chỉ hiện
biểu tượng. Khi thiếu chỗ, cho truy cập qua mục Thêm của nhóm công cụ hoặc hàng tiếp theo.
Không thu nhỏ vùng chạm để nhét thêm nút. Trên điện thoại, chọn ảnh được bằng một tay,
không phụ thuộc kéo thả hay clipboard ảnh.

## Hành vi tương tác

| Thao tác | Kết quả và phục hồi |
| --- | --- |
| Dán hoặc thả | Dán ở vùng chọn, thả tại điểm thả. Chỉ xử lý phần đã nhận diện, giữ chữ đúng một lần khi clipboard có cả chữ và ảnh. Dán chữ thường, nhận xét và mã ví dụ giữ hành vi cũ. Không tải tài nguyên từ HTML hay URL ngoài. |
| Chọn tệp | Ghi nhận vùng chọn trước khi mở hộp chọn của hệ thống. Hủy không sửa bài. Khi trở lại đúng Editor, khôi phục vị trí theo thay đổi hiện tại. Không giành lại focus nếu người dùng đã chuyển nơi khác. |
| Gõ tiếp | Đặt chỗ ngay, giữ thứ tự nhiều ảnh cùng lượt dù phản hồi về ngược. Theo dõi vị trí qua mọi lần sửa. Chỉ thêm khoảng cách cần thiết để tách ảnh, giữ ngắt dòng, khoảng trắng, H1, dấu và cấu trúc khổ thơ. Không xóa vùng chữ được chọn chỉ vì tải thất bại. |
| Đang gõ dấu | Trì hoãn thay nguồn và thay vùng đang soạn đến khi kết thúc composition. Không remount khi nháp 0 thành 1, đổi theme hoặc resize. Không chiếm Enter hay phím mũi tên của IME. |
| Chỉnh mô tả | Hiện trường một dòng có nhãn “Mô tả ảnh” khi tác giả chủ động sửa. Enter sau khi kết thúc IME xác nhận, Escape hủy và giữ bản trước. Trả focus về nút hoặc vị trí ảnh. Escape dấu Markdown trong mô tả. Không dùng tên tệp hay ID làm mô tả. |
| Xóa và hoàn tác | Cho hủy từng ảnh chờ và xóa ảnh đã chèn bằng bàn phím. Một lần hoàn tác không xóa phần đã gõ thêm sau thao tác khác. Bỏ ảnh hủy đúng lượt. Redo ảnh đã có ID hợp lệ không tải trùng. Kết quả muộn không hồi sinh ảnh đã bỏ. |
| Rời bài | Back, điều hướng nội bộ và đóng tab dùng cơ chế bảo vệ sẵn có trong giới hạn của trình duyệt. Nêu rõ phần còn mất, cho ở lại. Nếu bỏ thay đổi, hủy lượt, thu hồi URL xem trước. Không đặt focus lại trang cũ khi đã đi. |

## Trạng thái nhìn thấy

| Tình huống | Câu chữ và hành động đề xuất |
| --- | --- |
| Bài mới chỉ có ảnh | “Thêm tiêu đề hoặc vài chữ để lưu ảnh.” Giữ tại máy, cho bỏ. Không tạo nháp trống. |
| Đọc và nén | “Đang chuẩn bị ảnh…” và **Hủy**. Hiện bản xem trước khi có thể. |
| Đang tải | “Đang tải ảnh 2/3…” và **Hủy**. Chỉ hiển thị phần trăm khi đo được. Không hiện ba thông báo nổi. |
| Đã nhận ID, chưa lưu vào nháp | Giữ hình và vị trí. Tự lưu bình thường yên lặng. Khi mở chi tiết hoặc chờ kéo dài, hiện “Ảnh chưa được lưu vào bản nháp.” |
| Lỗi mạng hoặc chưa rõ kết quả | “Chưa tải được ảnh này.” **Thử lại** đối soát đúng lượt. **Bỏ ảnh** giữ nguyên chữ. Phần còn lại tiếp tục tự lưu. |
| Sai định dạng hoặc quá lớn | Nêu loại được nhận hoặc giới hạn thật từ chính sách. Cho **Chọn ảnh khác** hoặc **Bỏ ảnh**. Không lặp lại thao tác chắc chắn thất bại. |
| Nháp từ chối tham chiếu | Ngay tại ảnh, hiện **Ảnh “mô tả” không dùng được trong bài. Bỏ ảnh để lưu tiếp.** Nếu thiếu mô tả, dùng “Ảnh này không dùng được trong bài. Bỏ ảnh để lưu tiếp.” Cho **Bỏ ảnh** và giữ nguyên chữ. Khi rời trang, cho **Ở lại viết** để sửa hoặc **Bỏ thay đổi**. |
| Xung đột hoặc mất phiên | Giữ chữ và ảnh chưa xác nhận trong phiên phù hợp. Dùng luồng đăng nhập lại hoặc giải quyết xung đột của nháp. Không tự lưu đè hay chuyển ảnh sang tài khoản mới. |
| Muốn gửi khi còn ảnh chờ hoặc lỗi | Nêu “Còn ảnh chưa lưu.” và **Đến ảnh cần xử lý**. Chỉ di chuyển khi người dùng chọn. Không âm thầm gửi thiếu ảnh hoặc bỏ qua lần xác nhận nháp. |
| Đã lưu đúng phiên bản | Bỏ trạng thái chờ, giữ ảnh. Không thêm dấu tích, nhãn đã lưu hoặc toast. |

**Phân biệt Lưu và Gửi duyệt.** Cho lưu phần chữ và tham chiếu đã sẵn sàng dù một ảnh
khác đang lỗi. Tính cả ảnh chưa xong khi quyết định rời trang. Không hứa khôi phục ảnh
chưa gửi nếu tác giả tải lại hoặc đóng tiến trình. Nếu phiên bản nhận phản hồi đã cũ,
vẫn bảo vệ lần sửa mới.

## Khi đọc và duyệt

- Editor dùng trang trí cho ảnh và cho truy cập nguồn Markdown để sửa bằng bàn phím.
  Màn xem nháp đọc lại từ App. Hình xem trước còn ở bộ nhớ không chứng minh đã lưu.
- Reader và bản chỉ đọc giữ chỗ theo tỷ lệ máy chủ cấp, rộng tối đa bằng cột chữ, không
  cắt ảnh hoặc kéo giãn ảnh nhỏ. Không tạo dòng thừa trong thơ. Khi mất mạng, giữ mô tả
  và cho thử lại. Khi mất quyền, bỏ byte và dữ kiện cũ khỏi vùng hiển thị theo quyền mới.
- Staff nhìn ảnh giữa các đoạn của chính bản đang xét. Lỗi đọc phải ở ngay chỗ ảnh
  và ngăn thao tác duyệt khi chưa xem đủ. Không để nội dung riêng rơi sang màn công khai.
- Mô tả là văn bản thay thế. Tránh đọc lặp như chú thích. Ảnh chưa có mô tả có tên
  trung tính “Ảnh” trong vùng đọc. Nút thao tác phân biệt theo vị trí, ví dụ “Thử lại ảnh 2”.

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
3. Kiểm ở 320, 390 và từ 1.024 CSS px, chữ 100% và 200%, sáng/tối. Dùng bàn phím,
   cảm ứng, trình đọc màn hình và IME tiếng Việt thật. Ghi riêng tình huống mô phỏng.
   So vị trí dòng đang đọc trước/sau khi byte ảnh vào vùng giữ chỗ và độ trễ gõ khi
   dán bốn ảnh với cùng bài không tải ảnh. Ghi thiết bị, bộ ảnh và kết quả quan sát.
4. So cùng bản ở Editor, xem nháp, bản gửi, Staff và Reader. Thay A bằng B trong nháp rồi
   rút bài, kiểm cả URL ảnh cũ. Lưu kết quả theo [mốc Web](https://github.com/loveoverflowcom/vink/issues/1223).
   Chỉ sau mốc này mới lập bố cục native cho CMP theo host thực tế.
