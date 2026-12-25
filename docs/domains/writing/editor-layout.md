# Editor R4 · delta triển khai Web ngày 24/11/2026

Phạm vi [#475](https://github.com/loveoverflowcom/vink/issues/475), PR 1/2 của
[#428](https://github.com/loveoverflowcom/vink/issues/428). Nguồn thiết kế giữ nguyên theo
[LayoutSpec r4 ngày 23/11](https://docs.google.com/document/d/15iMZyQFaPRJ_0ExTnpdHe5zDAlav-OC-/edit)
và [bàn giao 13 ảnh, ZIP](https://github.com/loveoverflowcom/vink/issues/428#issuecomment-7103859904)
(`DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`). Báo cáo preview mô tả fixture riêng của thiết kế.
[VDR-EDITOR-R4@r1](../../decisions/proposals/editor/VDR-EDITOR-R4.r1.toml) còn `PENDING` trong kho quyết định.

Từ 07/12/2026, [LayoutSpec R7](../publication/publication-ux-r7.md) đặt tên màn “Chỉnh sửa tác phẩm” cho route có WorkId. Trạng thái xuất bản nằm trong Công khai, trạng thái lưu nằm ở thanh lưu.

## Bố cục và nguồn dữ liệu

- Route `/ban-viet/{id}` dùng một EditorView và DraftSession. Thanh đầu trang giữ nút Bàn viết,
  tên màn, lối Quản lý tác phẩm, trạng thái lưu, một ô thao tác lưu và menu Chi tiết lưu. Trước lần lưu đầu,
  nút “Lưu nháp” dùng biểu tượng lưu. Các lần sửa sau dùng “Lưu”. Khi chờ phản hồi, nút hiện
  “Đang lưu…” nếu tiến trình cần hiển thị. Từ 25/12/2026 (chủ sản phẩm chọn phương án A), nút “Lưu” luôn ở
  chỗ này khi bài đã có bản lưu: nền đậm khi còn thay đổi, nền nhạt khi không còn gì để gửi. Bấm lúc nền nhạt
  không gửi request, nút đổi thành “Đã lưu” kèm dấu tích trong 2 giây. Nút lưu chính trong giao diện tối dùng cặp màu
  `primary-fixed` và `on-primary-fixed`. Gửi kiểm duyệt và chuyển riêng tư là thao tác xác nhận trong phần Công khai.
- Trên Web `/desk/:id`, khi có bản đang đăng, thanh đầu đặt **Gửi bản mới** cạnh
  **Bàn viết** ([#1256](https://github.com/loveoverflowcom/vink/issues/1256)). Nút này mở phần
  xác nhận trong Tùy chọn, kể cả từ Mục lục và chế độ Tập trung. Ô Lưu và các nút khôi phục
  vẫn riêng. Trên màn hẹp, nhóm thao tác có thể xuống hàng. Giữ nguyên đích chạm khi gõ,
  trong lúc tự lưu và sau khi máy chủ xác nhận. Mở lại nháp vẫn có lối gửi.
- Mặt giấy dùng `bg-content`, cột bên rộng 17rem (nới tới 19rem chỉ bằng phần giấy 48rem không dùng,
  #593) và giấy tối đa 48rem. Dòng chữ trên giấy dài tối đa bằng dòng Reader
  ([#1013](https://github.com/loveoverflowcom/vink/issues/1013), mục
  [Độ dài dòng](#độ-dài-dòng-so-với-reader-1013)). Khi nội dung còn dưới 50rem
  sau rail và lề, cùng bảng Tùy chọn bài viết xuống dưới giấy và gập. Disclosure native theo
  container query, hỗ trợ Enter/Space; co màn khi focus trong bảng chuyển focus về summary.
  Khi đủ chỗ, bảng mở trừ khi thành viên đã tự gập ở bề rộng này lần trước
  ([#1012](https://github.com/loveoverflowcom/vink/issues/1012)): chỉ cú bấm của tác giả lên summary
  được nhớ, dưới dạng một cờ `localStorage` theo khóa băm của thành viên, cùng chỗ với tùy chọn
  giao diện. Mở lại bảng xóa cờ. Bảng chỉ áp trạng thái khi mount hoặc khi vượt breakpoint, không
  đổi lúc đang gõ. Storage trống, bị chặn hoặc lỗi thì mở như mặc định. Mở bảng để báo thiếu thông
  tin khi gửi hay khôi phục thẻ không ghi lại lựa chọn. Màn hẹp vẫn luôn gập khi mở. Gập không trả
  chỗ: đo ở 1440 px, cột bên vẫn rộng 300 px và giấy vẫn 768 px, chỉ chiều cao bảng giảm còn 48 px.
  Đổi bố cục khi gập là việc riêng, cần spec.
  Mục lục Markdown ở cùng cột phụ khi đủ chỗ và dùng sheet native khi hẹp.
- Trước lần lưu đầu, Tùy chọn liệt kê Dạng bài, Chủ đề và Công khai với biểu tượng khóa cùng
  một cột bên phải. Ba dòng chỉ để đọc. Lời nhắc dưới danh sách đổi theo trạng thái trống,
  có chữ hoặc đang lưu, và sự cố lưu. Chỉ tải thẻ và thông tin xuất bản khi máy chủ xác nhận
  đã tạo nháp. Hai tab Đã đăng và Bản nháp trên Bàn viết cách số lượng một khoảng `space-1`.
- Bảng Tùy chọn bài viết (#593): tiêu đề theo type role `section`, các nhóm cách bằng khoảng
  trống thay vì divider. Hai select Dạng bài và Định dạng dùng `SelectVariant::Underline` theo
  [R1-PR2 (#921)](../../../packages/ui-system/shared/components.md#adoption-product-web-r1-pr2--921).
  Chip và nút giữ `radius-full`. Chủ đề trống
  chỉ còn số lượng 0/3 và nút “Chọn chủ đề”. Thẻ đã lưu không có nhãn; “Chưa lưu thẻ”, đang lưu, lỗi,
  từ chối và xung đột vẫn hiện. Nút chính của Công khai rộng hết bảng.
- Theo WR-01, sau khi kết thúc gõ tổ hợp, nháp mới không có chữ ở cả tiêu đề và
  thân bài không tạo bản ghi. Bấm lưu chỉ hiện “Chưa có nội dung để lưu.”
  Khi hoàn tác về đúng nguồn đã xác nhận, có thể rời ngay nếu thẻ cũng không đổi
  và không còn lần ghi đang chờ hoặc chưa rõ kết quả.
  Xóa trắng nháp đã lưu giữ nguyên bản trên máy chủ. Hộp thoại cho chọn “Ở lại viết”
  hoặc “Giữ bản cũ và rời đi”. Nếu còn chữ chưa lưu, chọn “Bỏ thay đổi” hoặc
  “Lưu và rời đi”. Khi còn thẻ chưa lưu, cảnh báo mất thẻ và dùng “Bỏ thay đổi”.
  Nút phụ cùng hàng dùng chữ. Khi xếp dọc, “Giữ bản cũ và rời đi” dùng nền trung tính,
  “Bỏ thay đổi” dùng nền cảnh báo nhẹ. Nút chính giữ nền đặc.
  Nút đóng nằm cuối hàng tiêu đề. Nút này và Escape đều trở về vùng viết.
- Lưu yên lặng (#593 AC-12–14, [#1009](https://github.com/loveoverflowcom/vink/issues/1009),
  [VDR-EDITOR-SAVE-PROJECTION@r4](../../decisions/proposals/editor/VDR-EDITOR-SAVE-PROJECTION.r4.toml)
  `PENDING`): khi chữ và thẻ cùng được xác nhận, thanh lưu vẫn yên lặng và giữ “Chi tiết lưu”.
  Khi lưu không thành, readout nói rõ loại sự cố bằng chữ ngay trên thanh lưu (CHOICE-03 đề xuất chờ chủ
  sản phẩm chốt): “Mất kết nối” (`Offline`), “Chưa rõ đã lưu” (`Network`, `Unexpected`), “Máy chủ lỗi”
  (`Unavailable`), “Phiên hết hạn” (`Unauthenticated`), “Bị từ chối” (`Forbidden`, `NotFound`, `Invalid`),
  “Tiêu đề cần sửa” (`InvalidTitle`), “Thẻ bị từ chối” (`TagStatus::Refused`) và lỗi tải thẻ
  (“Lỗi tải thẻ” hoặc theo loại lỗi mạng/máy chủ/phiên/từ chối). Các hành động (Lưu, Thử lưu lại,
  Sửa tiêu đề, Xử lý xung đột…), chuyển focus và hộp thoại rời trang giữ nguyên. Readout giữ bề ngang
  dành sẵn. Ô hành động luôn giữ chiều cao nút nên giấy không nhảy khi Lưu, Thử lại hay Sửa tiêu đề
  xuất hiện. Khi vùng Editor rộng từ 64rem (bảng tùy chọn docked, thanh đầu trang ít nhất 45,75rem; gồm
  1280/1440 CSS px với chữ 100%), ô này không giữ chỗ bề ngang lúc trống: thanh lưu nới về phía tên màn,
  còn mép cuối thanh và Chi tiết lưu đứng yên ([#1007](https://github.com/loveoverflowcom/vink/issues/1007), CHOICE-01 A).
  Hẹp hơn, kể cả khi phóng chữ, ô hành động vẫn giữ bề ngang dành sẵn để thanh lưu xếp hàng như nhau ở
  mọi trạng thái lưu. Khi vùng Editor rộng tối đa 15rem, dành chỗ cho hai dòng nhãn và thu gọn
  khoảng đệm nút để cả “Chưa rõ đã lưu” và “Thử lưu lại” vừa ở 320px với chữ 200%.
  Ở màn hẹp, hàng thanh lưu lúc clean chỉ còn icon Chi tiết lưu
  (đánh đổi có chủ đích: tránh xô chữ khi đang gõ). Chi tiết lưu dùng icon thông tin, khác ⋮ của Quản lý
  và khác “…” của menu. Autosave chữ sau lần gửi đầu: 5 giây sau lần
  gõ cuối readout yên lặng nhưng nút Lưu vẫn còn; lượt gửi của timer chỉ hiện “Đang lưu” khi quá
  1,2 giây. Hết 5 giây mà timer chưa gửi được (IME đang soạn, hộp thoại rời trang, tài khoản chưa xác
  nhận) thì hiện “Chưa lưu”. Live region `role=status` luôn có mặt, thông báo một lần khi chuyển
  sang lỗi, giữ yên khi gõ tiếp với cùng lỗi và khi lưu thành công.
  `#save-slot[data-status]` và `#work-info[data-tag-status]` giữ trạng thái thật cho owner và test.
  Focus ở nguyên nút Lưu sau ACK. Khi bấm gửi duyệt, thanh lưu không báo tiến trình của lần lưu đó;
  nút gửi báo thay ([vùng công khai](../publication/author-publication-design.md#states)).
- Dạng bài dùng select, giữ tối đa ba chủ đề và giữ ô tìm/chip đã chọn khi gập bảng. Định dạng giữ
  xem trước đích, Hủy và Áp dụng. Công tắc Công khai chỉ đổi ý định; trạng thái áp dụng và tên bản
  đang chờ duyệt lấy từ máy chủ, chỉ thay đổi qua hành động riêng hiện có. Bảng gập vẫn báo Chờ duyệt.
- Tác giả thử lưu lại tại thanh lưu. Xử lý xung đột chữ mở dialog có “Ở lại viết” và “Lưu đè bản
  của tôi”. Guard rời hai bước và các lựa chọn xử lý xung đột thẻ tiếp tục dùng các owner hiện có.
  Màu và cỡ chữ (100%/125%) chỉnh tại `/toi`; 200% dùng cho kiểm stress.

## Viết tập trung trên Web ([#1077](https://github.com/loveoverflowcom/vink/issues/1077))

Tác giả chọn **Tập trung** trong thanh đầu để viết tiếp trên cùng mặt giấy. Lựa chọn chỉ
áp dụng cho lần mở bản thảo hiện tại. Khi mở lại hoặc đổi bản thảo, bố cục thường trở lại.
Khi có cột phụ, nút nằm trên cột này để chừa chỗ cho thao tác lưu. Trên màn hẹp,
nút nằm cùng nhóm với Quản lý. Thứ tự Tab đặt nút trước thanh lưu ở cả hai bố cục.

```text
Screen /ban-viet/{id} — Markdown
  Row thanh đầu — Bàn viết, tên màn dành cho trình đọc màn hình, Thoát tập trung, thanh lưu và Chi tiết lưu
  Column mặt giấy — nội dung và lỗi nhập
```

- Ẩn điều hướng chính và bỏ khoảng trống của nó. Giữ giấy ở giữa, rộng tối đa 48rem,
  giữ giới hạn dòng của Reader. Trên màn hẹp, thanh đầu xuống hàng để giữ lối thoát và
  thao tác lưu. Quản lý, Tùy chọn bài viết và công cụ Markdown tạm ẩn. Đóng Mục lục và
  menu cấp tiêu đề khi vào. Markdown vẫn hiển thị trực tiếp.
- Chạm, bấm chuột hoặc dùng Enter/Space trên nút. Khi vào, trả con trỏ về trường viết
  gần nhất, hoặc nội dung nếu vừa chọn thẻ. **Thoát tập trung** trả lại bố cục thường,
  giữ nút tại chỗ trong thứ tự bàn phím. Giữ nguyên EditorView, vùng chọn, lịch sử hoàn tác
  và dữ liệu chưa lưu. Thao tác này không ghi lựa chọn gập bảng hay tạo phiên bản.
- Thanh lưu tiếp tục báo lỗi. Khi chọn xử lý lỗi thẻ, hiện lại bố cục thường, mở Tùy chọn
  và chuyển tiêu điểm đến chỗ cần xử lý. Liên kết Bàn viết vẫn qua kiểm tra rời trang.
  Kịch bản `editor` và `editor-format` kiểm chuyển bố cục, khôi phục và nhập liệu.
  [Đề xuất R4](../../decisions/proposals/editor/VDR-EDITOR-R4.r2.toml) vẫn `PENDING`.

## Độ dài dòng so với Reader (#1013)

CHOICE-04 A của [Epic #1006](https://github.com/loveoverflowcom/vink/issues/1006) (hướng “Theo đề
xuất” ngày 10/12/2026, chốt sau số đo): người viết thấy dòng chữ dài như người đọc thấy ở
`/tac-pham/{id}`. Đây là lựa chọn bố cục, không phải signoff của `VDR-EDITOR-R4`.

- Thanh công cụ Markdown và nội dung dùng chung một cột chữ, dài tối đa
  `--vk-measure` (42rem), cùng token giới hạn `#reader`. Giấy vẫn rộng tối đa 48rem và thẳng mép
  với thanh đầu trang. Padding ngang của giấy là `max(inset, (100% − measure) / 2)`: phần giấy
  measure không dùng thành lề, không bao giờ nhỏ hơn inset cũ (`clamp(space-4, 3vw, space-6)`;
  dưới 760px là `min(space-4, 5vw)`). Không đổi token, font, cỡ chữ đọc, bố cục Reader, cột Tùy
  chọn 17–19rem, ngưỡng docked 50rem hay ngưỡng thanh lưu 64rem.
- Giấy hẹp hơn measure cộng hai inset thì cột chữ là giấy trừ hai inset, như trước. Khi đó dòng
  viết ngắn hơn dòng đọc vì Editor còn cột Tùy chọn bài viết (1024px; 1440px chữ 150%). Màn
  320/390px giữ nguyên lề và bề rộng chữ.
- Reader tự hẹp hơn measure khi viewport trừ rail không đủ 42rem; Editor thu gọn rail nên ở các ô
  đó dòng viết dài hơn dòng đọc tối đa 47px nhưng không vượt measure (1280px chữ 150/200%, 1440px
  chữ 200%). Giữ khác có chủ đích: khớp từng pixel buộc Editor tính theo rail của một route khác,
  còn measure là giới hạn đọc chung.
- Phương án loại: giữ khoảng 45rem (người viết thấy dòng dài hơn người đọc 48px ở 1280/1440px chữ
  100%, chỗ ngắt dòng khi viết khác khi đọc); thu giấy về measure cộng inset (cùng cột chữ nhưng
  thanh đầu trang hẹp dưới 45,75rem mà CHOICE-01 A cần ở ngưỡng 64rem, và cột Tùy chọn dịch chỗ).

Số đo measured, Chrome for Testing 158 thật, tác phẩm mẫu `33333333-…` ở cả `/ban-viet/{id}` và
`/tac-pham/{id}`, Literata đã tải, cỡ chữ đổi bằng font-size gốc. Bảng đủ 320–1440px ×
100/150/200% nằm trong PR của #1013.

| Viewport · chữ | Reader | Editor trước | Editor sau |
| --- | --- | --- | --- |
| 1280 · 100% | 672 | 720 | 672 |
| 1440 · 100% | 672 | 720 | 672 |
| 1280 · 150% | 964 | 1016 | 1008 (= measure) |
| 1440 · 150% | 1008 | 738 | 738 (cột Tùy chọn docked) |
| 1280 · 200% | 932 | 979 | 979 |
| 1440 · 200% | 1092 | 1130 | 1130 |

## Bộ chọn chủ đề và quản lý tác phẩm (#869)

```text
Screen /ban-viet/{id} — tác giả viết và quản lý tác phẩm
  Region #editor-heading — Bàn viết, tên màn, nút Quản lý tác phẩm
    Overlay #editor-work-actions — Thông tin bài viết (desktop popover ≥ 760 px; mobile sheet < 760 px)
      Region #editor-save-details — hai hàng độc lập Bản nháp và Thẻ, kèm ghi chú/phục hồi tại hàng lỗi
      Disclosure #editor-shortcuts-details — Phím tắt đóng mặc định (chỉ desktop)
      Action #editor-delete-work — Xóa bài viết (khi can_delete)
  Region #editor-toolbar — trạng thái và hành động lưu
  Region #editor-paper — bản thảo
  Region #work-options — Tùy chọn bài viết
    Region #work-tags — Dạng bài nếu có dữ liệu hoặc cần phục hồi, Chủ đề n/3 và chip
      Overlay #work-tags-picker — nhãn Tìm chủ đề phía trên SearchVariant::Underline, trạng thái, một danh sách cuộn
    Region Công khai — công tắc và hành động theo phiên bản
  Dialog #delete-work-dialog — xác nhận xóa
```

- **Thông tin bài viết (#1154, CHOICE-01 B):** chọn giữ popover native neo vào nút ⋮ trên
  desktop (`≥ 760 px`, rộng 320–360 px) và dùng modal `DialogKind::Sheet` trên mobile (`< 760 px`)
  với một nguồn `is_compact_overlay` từ listener resize duy nhất để luôn chỉ có một `#editor-work-actions`,
  một vòng đời focus và giữ trạng thái mở khi đổi cỡ màn hình. Thân cửa sổ không lặp câu
  “Thông tin bài viết.”; hai hàng `Bản nháp` và `Thẻ` đọc từ projection có kiểu (`project_work_save_details`)
  độc lập nhau, chỉ hiện phiên bản đã xác nhận và đặt ghi chú/phục hồi tại đúng hàng lỗi.
  Phím tắt bỏ hẳn trên mobile, thu gọn vào `#editor-shortcuts-details` trên desktop. Nút xóa
  nền đỏ nhẹ tách riêng ở cuối khi `can_delete`, không nhận focus mặc định.

- Dùng popover native trên nền tonal. Màn rộng neo bộ chọn vào nút; màn hẹp đặt
  ở đầu vùng nhìn và giới hạn chiều cao theo vùng còn lại khi bàn phím xuất hiện.
  Mở bộ chọn giữ nguyên vị trí mặt viết. Gập bảng đóng popover nhưng giữ lựa chọn
  và câu tìm kiếm. Xem [quy tắc tương tác của bộ chọn](../discovery/tag-selection-design.md#bộ-chọn-compact-trong-editor-869).
- Nút “Quản lý” có tên truy cập “Quản lý tác phẩm”. Nút nằm cùng nhóm tiêu đề
  màn chi tiết, bên ngoài thanh lưu và Tùy chọn bài viết. Tác giả có bản nháp đã
  tải và phiên xác nhận mới thấy nút.
  Sau khi hủy xác nhận, focus về nút quản lý đang hiện. [Luồng xóa của tác giả](../publication/author-web.md#xóa-tác-phẩm-692-810).
- Đối chiếu khi bảng đóng, picker mở với catalog, kết quả, đủ ba chủ đề, lỗi và
  khi mở quản lý/xác nhận. Kiểm cả giao diện sáng/tối với chữ 100%/200%.
  Kiểm riêng trạng thái bàn phím, bảo toàn EditorView và nội dung bản thảo.

## Focus trên mặt viết (#526)

Trong `/ban-viet/{id}`, mặt giấy có một vùng nhập Markdown.

| Vùng | Khi đặt con trỏ bằng chuột hoặc bàn phím |
| --- | --- |
| Markdown · Nội dung | Một EditorView giữ selection và caret. Caret là chỉ báo focus duy nhất của vùng nội dung, không có vạch lề. Markdown vẫn lấy tiêu đề từ H1 đầu tiên. |
| Markdown · Nội dung trống ([#1008](https://github.com/loveoverflowcom/vink/issues/1008)) | Runtime EditorView hiện một dòng gợi ý duy nhất “# Tiêu đề bài viết” (bỏ dòng gợi ý viết thứ hai theo góp ý 18/12/2026), bằng chữ đọc màu `on-surface-variant`, bắt đầu tại line box đầu và tự xuống dòng trong khổ giấy. Gợi ý là lớp phủ `aria-hidden` nằm ngoài vùng contenteditable. Widget placeholder của CodeMirror bị Chrome tính vào value của textbox nên không dùng. Tên truy cập vẫn là “Nội dung”, value rỗng. Gợi ý không vào source, không được lưu, không thành tiêu đề và không vượt `MISSING_H1`. Ký tự đầu, kể cả lúc soạn IME, làm gợi ý ẩn mà caret và composition giữ nguyên; xóa hết chữ thì gợi ý trở lại. Bản Mặc định giữ “Chưa đặt tên” ở tiêu đề, nội dung không có gợi ý. Câu gợi ý là đề xuất, chủ sản phẩm chốt trong PR. |

Vùng nội dung không có vạch lề: theo góp ý của chủ sản phẩm ngày 20/12/2026, vạch cạnh dòng đầu
dễ bị nhầm với caret. Caret gốc theo điểm gõ, dùng màu primary của theme và là chỉ báo focus; kích
thước text giữ nguyên lúc Tab, chạm hoặc click. Tiêu đề lỗi giữ viền lỗi cùng thông báo liên kết
của textarea. Nội dung thiếu giữ liên kết đến thông báo lỗi. Forced-colors dùng viền focus hệ thống.
Vạch lề của [#613](https://github.com/loveoverflowcom/vink/issues/613), [#709](https://github.com/loveoverflowcom/vink/issues/709) và [#842](https://github.com/loveoverflowcom/vink/issues/842) đã được bỏ.

Ảnh dưới đây ghi lại delta lịch sử của [#526](https://github.com/loveoverflowcom/vink/issues/526).
[VDR-EDITOR-R4@r2](../../decisions/proposals/editor/VDR-EDITOR-R4.r2.toml) là đề xuất `PENDING`.
Ảnh concept có trạng thái `NO_APPROVED_REFERENCE`.
ghép ba cặp crop cùng tọa độ từ Chrome 158, giao diện tối, viewport 1440 × 900, DPR 1, chữ 100%.
Cột trái là focus bằng chuột tại `52e8dbd5`, cột phải là focus bằng Shift+Tab với bản sửa `1e90cbdf`.

## Delta đối với nút con mắt trong r4

Bỏ nút con mắt và hộp thoại Xem trước bản nháp. Markdown Live Preview vẫn nằm ngay trong
EditorView. Reader và màn kiểm duyệt vẫn
render snapshot đúng quyền. Nháp riêng và snapshot kiểm duyệt giữ quy tắc không tính lượt xem
([PUB-01, VIEW-05](../../product/requirements.md)).

## Kiểm kê dọn legacy (#476)

PR 1 ([#482](https://github.com/loveoverflowcom/vink/pull/482)) xóa phần chỉ phục vụ hộp thoại xem
trước. PR 2 rà lại caller trên `develop@9e2eac57` (sau #482 và các thay đổi tới #508), gồm cả
feature `browser`, Preview, bridge JS và oracle browser.

| Ứng viên | Quyết định | Caller trước / hiện tại và lý do |
| --- | --- | --- |
| `#draft-preview`, `#preview`, `#preview-close`, `open_preview`, `.vk-preview`, `status_text` (`desk.rs`, `vink.css`) | `REMOVE` (#482) | Chỉ phục vụ modal xem trước bản nháp độc lập đã bỏ theo delta 24/11. Browser smoke giữ oracle vắng `#preview`/`#draft-preview` trong SSR, DOM và AX. |
| `.vk-editor-recovery .vk-ui-supporting-details*`, `.vk-editor-heading__title`, `.vk-editor-work-info`, `.vk-editor-format`, nút mẫu “Xem trước” của `screen.editor` | `REMOVE` (#482) | Không còn caller sau khi gom vào `#work-options`. |
| Override `@layer legacy` đấu với `@layer utilities` (`vink.css`, `patterns.css`, `tags.rs`, `work_info.rs`) | `CONSOLIDATE` (#482) | Utility theo prop/owner; `.vk-tag-query` + `[hidden]` cùng `@layer legacy` trong `patterns.css`. |
| `EditorToolbar`: prop `paper_first`, `compact_details`, `utilities`, `children`; nhánh mặc định (`SupportingDetails`, nền container) và summary “Thêm” | `REMOVE` | Ngoài test, chỉ Editor (`desk.rs`) và specimen `screen.editor` gọi pattern, cả hai đã dùng `paper_first=true compact_details=true`. Pattern còn một anatomy R4: readout, `save_action` và `<details id="editor-save-details">` “Chi tiết lưu”; `status_detail` bắt buộc. Xóa CSS nền/padding `.vk-editor-toolbar`, `--paper-first`, `__actions`, `__status > details`, `.vk-ui-supporting-details__content` và icon xoay của summary. `editor_tools.rs` đổi sang oracle R4. CMP `EditorToolbar` có chữ ký riêng, không đổi. |
| `BodySource::set_format`, `EditorHandle::set_format`, extern và bridge `setFormat`, `setFormat` trong `editor.ts` (đều `#[allow(dead_code)]` hoặc không caller) | `REMOVE` | #1141 bỏ cả `applyConvertedDocument`. |
| `document::has_text` | `REMOVE` | Caller duy nhất là `#draft-preview` (gỡ ở #482); Reader và kiểm duyệt không dùng. |
| `DraftSession::needs_manual_save`, `TagSession::revert` | `RETAIN` dưới `#[cfg(test)]` | Không control nào gọi từ khi tạo (#217, #99). Test dùng chúng làm oracle cho `manual_save_parts` và để replay đổi lựa chọn khi đang lưu; editor gọi `begin_manual_save`. |
| `stickyAboveId`, `TOOLBAR_ID`, `EditorView.scrollMargins` và khoảng tránh toolbar sticky (`editor.ts`, `editor.rs`) | `REMOVE` | Từ #218 thanh lưu nằm trong luồng tài liệu (`position: static`, browser smoke kiểm). Nhánh chỉ chạy khi toolbar `sticky` nên không còn reachable. `ensureCaretVisible` giữ kiểm theo mép viewport. |
| `.vk-save-status[data-status="dirty"]`, `[data-status="pending"]` (`vink.css`) | `REMOVE` | Không có producer. App phát `saved/unsaved/saving/failed/conflict/loading`; Preview đổi `dirty → unsaved`, `pending → saving`. |
| `margin-top` của `.vk-notice__actions`, `.vk-desk--editor .vk-notice__actions`, hai rule `margin: 0` ở recovery thẻ/Công khai | `CONSOLIDATE` | Mọi `.vk-notice__actions` nằm trong `.vk-editor-recovery` của `WorkInfo`/`PublicationPanel`, margin tính ra luôn bằng 0. Giữ một rule flex/gap. |
| `.vk-editor-paper .vk-editor-body`, `.vk-editor-paper … .cm-content` và padding `@media (max-width: 30rem)` (`web.css`) | `CONSOLIDATE` | `BodyEditor` chỉ có caller trong `.vk-editor-paper`. Rule của giấy luôn thắng nên gộp giá trị vào rule gốc và xóa override chết. |
| `.vk-editor-topbar .vk-draft-action-icon` 18px, `justify-content` lặp ở summary, `.vk-save-slot`/`.vk-save-slot__readout { min-width: 0 }`, lớp `vk-editor-toolbar__status` | `REMOVE` | Trùng token `--vk-size-draft-action-icon` (18px), rule trong `patterns.css` hoặc utility `min-w-0` trên chính phần tử; lớp trạng thái không còn CSS hay test dùng (`#save-slot`/`.vk-save-slot` là hook). |
| Chuỗi lớp recovery `vk-editor-recovery [&>.vk-ui-notice]…` (5 nơi) | `CONSOLIDATE` | Hằng `work_info::RECOVERY_CLASS` cho thẻ và Công khai. |
| Builder `SaveDraftRequest` lặp ở lưu và đổi định dạng, kiểm reconcile sau lỗi, đuôi xử lý ACK chữ/thẻ, `status_detail`/`save_is_uncertain`, ba helper test `draft_status_*`, ba SVG nút Gửi/Lưu, focus `prevent_scroll` (`desk.rs`, `publication.rs`) | `CONSOLIDATE` | Dùng `save_request`, `reconcile_after_failure`, `after_ack`, `text_detail` với `tag_state::uncertain`, `SaveSlotAction::save_or_send`, `DraftActionIcon::paths` và `shell::focus_without_scroll`. Chuỗi hiển thị, payload và thứ tự ACK → focus → rời trang giữ nguyên. Test đơn vị đọc `slot_view`/`text_detail`, đúng chuỗi UI hiển thị. |
| `TagSelector` non-compact, `SupportingDetails`, `ReadingDocument`, `IconName::Visibility` | `RETAIN` | `TagSelector` mặc định là pattern TAG-PR-05 dùng chung với CMP (`Tags.kt`, `TagSpecimens.kt`) và có oracle `composition.tag-selector` trong `preview-smoke.mjs`; App dùng `compact=true`. `SupportingDetails` còn Preview/CMP, `ReadingDocument` phục vụ Reader và kiểm duyệt, `Visibility` phục vụ `AuthorWorkRow`. |
| `.vk-editor-heading__back`, `{view! {…}.into_any()}` quanh `WorkInfo`/`PublicationPanel`, `cfg_attr(not(feature = "browser"), allow(dead_code))` của `QUERY_ID`/`TagLoad` | `RETAIN` | Nút Bàn viết là control R4 mang ngữ nghĩa link trong forced colors (`LinkText`) và padding có icon đứng trước. Đổi sang tonal button chung là đổi giao diện, cần qualification riêng. Type erasure giữ độ sâu kiểu dưới giới hạn đệ quy (#482). Hai mục cfg chỉ có caller trong code trình duyệt. |

### Hồi quy tích hợp phát hiện khi kiểm PR 2

- `restore_lost_focus` (`publication.rs`): #482 bỏ heading `#publication-title` vốn là đích focus
  dự phòng trong vùng. Khi “Gửi lại bản đã chụp” biến mất lúc lệnh còn chạy, công tắc Công khai
  bị khóa nên focus rơi ra `#work-options-toggle` ngoài vùng; `publication-author` FAIL cả trên
  `develop@9e2eac57`. Thứ tự mới: `#publication-primary` → `#audience-public` →
  `#publication-refresh` (IconButton dùng `aria-disabled`, vẫn nhận focus) → `#work-options-toggle`
  chỉ khi bảng gập.
- `exactVersion` trong `publication-author-smoke.mjs` đọc bản trên máy chủ ngay khi vùng chuyển
  `failed`, tức trước khi PUT vừa thả được trả lời, nên đua với lần commit. Kiểm thử giờ chờ editor
  nhận ACK (`unsaved`) rồi mới đọc; bốn điều kiện của oracle giữ nguyên.

## Kiểm chứng và phần tiếp theo

Ảnh bàn giao thuộc preview. Kết quả PR 1 nằm trong [#482](https://github.com/loveoverflowcom/vink/pull/482).
Kết quả PR 2 ghi trong PR của #476. `VDR-EDITOR-R4@r1` giữ trạng thái `PENDING` cho tới khi có
signoff đúng revision.
