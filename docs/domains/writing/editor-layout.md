# Editor R4 · delta triển khai Web ngày 24/11/2026

Phạm vi [#475](https://github.com/loveoverflowcom/vink/issues/475), PR 1/2 của
[#428](https://github.com/loveoverflowcom/vink/issues/428). Nguồn thiết kế giữ nguyên theo
[LayoutSpec r4 ngày 23/11](https://docs.google.com/document/d/15iMZyQFaPRJ_0ExTnpdHe5zDAlav-OC-/edit)
và [bàn giao 13 ảnh, ZIP](https://github.com/loveoverflowcom/vink/issues/428#issuecomment-7103859904)
(`DESIGN_PROPOSED`, `NO_APPROVED_REFERENCE`). Báo cáo preview mô tả fixture riêng của thiết kế.
[VDR-EDITOR-R4@r1](../../decisions/proposals/editor/VDR-EDITOR-R4.r1.toml) còn `PENDING` trong kho quyết định.

Từ 07/12/2026, [LayoutSpec R7](../publication/publication-ux-r7.md) đặt tên màn “Chỉnh sửa bài viết” cho route có WorkId. Trạng thái xuất bản nằm trong Công khai, trạng thái lưu nằm ở thanh lưu.

Ngày 28/12/2026, chủ sản phẩm duyệt [LayoutSpec r5 · Dàn ý khi viết và đọc](writing-outline-layout.md)
([#1425](https://github.com/loveoverflowcom/vink/issues/1425)): chọn thẻ trước khi gõ, nút kiểu dòng thay nút H và mục lục chỉnh được.
Trên Product Web, thanh Markdown đọc kiểu dòng và vùng chọn trực tiếp từ CodeMirror.
Mỗi lệnh cấu trúc áp dụng trên đúng thế hệ nguồn đã mở thao tác, trong một giao dịch hoàn tác được.
Cây đề mục, số từ và trạng thái thu nhánh chỉ phục vụ giao diện. Máy chủ vẫn nhận Markdown nguyên văn.

## Bố cục và nguồn dữ liệu

- Route `/desk/{id}` dùng một EditorView và DraftSession. Thanh đầu trang giữ nút Bàn viết,
  tên màn, lối Quản lý tác phẩm, trạng thái lưu, một ô thao tác và menu Chi tiết lưu.
- Ô thao tác có đúng một nút `#save` ([#1435](https://github.com/loveoverflowcom/vink/issues/1435)). Nhãn theo quyền
  hiển thị và tình trạng máy chủ xác nhận: “Lưu”, “Lưu và gửi duyệt”, “Lưu và chuyển riêng tư”, “Đang chờ duyệt” hoặc
  “Đang công khai” ([bảng nhãn](writing-outline-layout.md#nút-duy-nhất-ở-đầu-trang-w1)). Bảng bên không có nút lưu hay gửi.
  Khi chỉ lưu nháp, nền đậm nếu còn thay đổi và nền nhạt nếu không còn gì để gửi. Bấm lúc nền nhạt không gửi request,
  nút đổi thành “Đã lưu” kèm dấu tích trong 2 giây. Khi chờ phản hồi, nút hiện “Đang lưu…”, “Đang gửi duyệt…” hoặc
  “Đang chuyển riêng tư…”. Nút chính trong giao diện tối dùng cặp màu `primary-fixed` và `on-primary-fixed`.
- Ở khung hẹp, ô thao tác xin cùng một bề rộng với mọi nhãn, nên đổi “Lưu” thành “Đang lưu…” không dời hàng. Nhãn dài
  nở vào chỗ trống còn lại rồi mới xuống hai dòng. Dưới 23rem, nút bỏ biểu tượng; từ 18rem
  tới 23rem, ô xin ít hơn để “…” ở cùng hàng.
- Bài đang đăng có bản sửa vẫn thấy ngay lối gửi ở đầu trang, kể cả từ Mục lục, chế độ Tập trung và khi mở lại nháp
  ([#1256](https://github.com/loveoverflowcom/vink/issues/1256)). Giữ nguyên đích chạm khi gõ, trong lúc tự lưu và sau
  khi máy chủ xác nhận.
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
- Trước lần lưu đầu, Tùy chọn dùng danh mục thật. Dạng bài và Chủ đề ở trong phiên soạn.
  Chỉ chọn thẻ thì khi rời có “Ở lại viết” hoặc “Bỏ lựa chọn và rời đi”. Quyền hiển thị chọn được ngay, mặc định
  “Công khai”. Bấm “Lưu và gửi duyệt” tạo nháp rồi gửi đúng bản đó.
  Phản hồi tạo nháp xác nhận chữ trước khi ghi lựa chọn hiện tại theo phiên bản thẻ.
  Hai tab Đã đăng và Bản nháp trên Bàn viết cách số lượng một khoảng `space-1`.
- Bảng Tùy chọn bài viết (#593, #1425) dùng tiêu đề theo type role `section` và khoảng trống giữa nhóm.
  Select Dạng bài dùng `SelectVariant::Standard`. Ô Dạng bài và ô Chủ đề cao ít nhất 44 px.
  Chip và nút giữ `radius-full`. Chủ đề trống
  chỉ còn số lượng 0/3 và ô “Thêm chủ đề”. Thẻ đã lưu không có nhãn; “Chưa lưu thẻ”, đang lưu, lỗi,
  từ chối và xung đột vẫn hiện, ở dưới các lựa chọn để ô đang gõ không bị đẩy xuống.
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
  [VDR-EDITOR-SAVE-PROJECTION@r6](../../decisions/proposals/editor/VDR-EDITOR-SAVE-PROJECTION.r6.toml)
  [ACCEPTED](../../decisions/signoffs/editor/VDR-EDITOR-SAVE-PROJECTION.r6.toml)): khi chữ và thẻ cùng được xác nhận, thanh lưu vẫn yên lặng và giữ “Chi tiết lưu”.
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
  và khác “…” của menu. Sau lần gõ hoặc chọn Dạng bài, Chủ đề cuối, tự lưu sau 3 giây.
  Trong 5 giây, thanh lưu yên lặng và giữ nút Lưu. Khi tự lưu, chỉ hiện “Đang lưu” khi quá
  1,2 giây. Hết 5 giây mà timer chưa gửi được (IME đang soạn, hộp thoại rời trang, tài khoản chưa xác
  nhận) thì hiện “Chưa lưu”. Live region `role=status` luôn có mặt, thông báo một lần khi chuyển
  sang lỗi, giữ yên khi gõ tiếp với cùng lỗi và khi lưu thành công.
  `#save-slot[data-status]` và `#work-info[data-tag-status]` giữ trạng thái thật cho owner và test.
  Focus ở nguyên nút sau ACK. Khi bấm “Lưu và gửi duyệt”, readout không báo riêng lần lưu đó;
  cùng nút ấy báo “Đang gửi duyệt…” ([vùng công khai](../publication/author-publication-design.md#states)).
- Dạng bài dùng select, giữ tối đa ba chủ đề và giữ ô tìm/chip đã chọn khi gập bảng. Lựa chọn
  Công khai/Chỉ mình tôi chỉ đổi ý định, nhãn nút đầu trang và câu giải thích; trạng thái áp dụng và bản
  đang chờ duyệt lấy từ máy chủ, chỉ thay đổi khi bấm nút đầu trang.
- Tác giả thử lưu lại tại thanh lưu. Xử lý xung đột chữ mở dialog có “Ở lại viết” và “Lưu đè bản
  của tôi”. Bấm Bàn viết khi còn sửa đổi thì lưu ngay và đợi xác nhận rồi đi. Giữ hộp thoại cho lỗi,
  xung đột, ảnh chưa lưu, bài đã xóa hết chữ, nháp trắng chỉ có thẻ và các lối ra khác.
  Khi có mạng, [đối chiếu trước khi tự lưu tiếp](unified-save-design.md).
  Màu và cỡ chữ (100%/125%) chỉnh tại `/settings`; 200% dùng cho kiểm stress.

## Viết tập trung trên Web ([#1077](https://github.com/loveoverflowcom/vink/issues/1077))

Tác giả chọn **Tập trung** trong thanh đầu để viết tiếp trên cùng mặt giấy. Lựa chọn chỉ
áp dụng cho lần mở bản thảo hiện tại. Khi mở lại hoặc đổi bản thảo, bố cục thường trở lại.
Khi có cột phụ, nút nằm trên cột này để chừa chỗ cho thao tác lưu. Trên màn hẹp,
nút nằm cùng nhóm với Quản lý. Thứ tự Tab đặt nút trước thanh lưu ở cả hai bố cục.

```text
Screen /desk/{id} — Markdown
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
`/w/{id}/{slug}`. Đây là lựa chọn bố cục, không phải signoff của `VDR-EDITOR-R4`.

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
Screen /desk/{id} — tác giả viết và quản lý tác phẩm
  Region #editor-heading — Bàn viết, tên màn, nút Quản lý tác phẩm
    Overlay #editor-work-actions — Thông tin bài viết (desktop popover ≥ 760 px; mobile sheet < 760 px)
      Region #editor-save-details — hai hàng độc lập Bản nháp và Thẻ, kèm ghi chú/phục hồi tại hàng lỗi
      Disclosure #editor-shortcuts-details — Phím tắt đóng mặc định (chỉ desktop)
      Action #editor-delete-work — Xóa bài viết (khi can_delete)
  Region #editor-toolbar — trạng thái và hành động lưu
  Region #editor-paper — bản thảo
  Region #work-options — Tùy chọn bài viết
    Region #work-tags — Dạng bài nếu có dữ liệu hoặc cần phục hồi, Chủ đề n/3
      Field #work-tags-query — ô “Thêm chủ đề”, gợi ý mở ngay dưới ô khi gõ
      List — chủ đề đã chọn, mỗi nhãn có nút ×
    Region #publication — Quyền hiển thị, trạng thái và câu giải thích, không có nút gửi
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

- Chủ đề là một ô gõ kèm gợi ý, không có lớp nổi riêng ([#1435](https://github.com/loveoverflowcom/vink/issues/1435)).
  Với chuột và từ 1024 px, gợi ý nổi ngay dưới ô. Hẹp hơn hoặc trên màn chạm, gợi ý nằm trong bảng và đẩy phần dưới
  xuống. Khi bàn phím ảo che màn hình, bảng trượt thu theo vùng còn thấy và cuộn ô đang gõ lên trên bàn phím.
  Gõ và chọn giữ nguyên vị trí mặt viết. Gập bảng giữ lựa chọn và chữ đang tìm.
  Xem [quy tắc tương tác](../discovery/tag-selection-design.md#ô-chủ-đề-1435).
- Nút “Quản lý” có tên truy cập “Quản lý tác phẩm”. Nút nằm cùng nhóm tiêu đề
  màn chi tiết, bên ngoài thanh lưu và Tùy chọn bài viết. Tác giả có bản nháp đã
  tải và phiên xác nhận mới thấy nút.
  Sau khi hủy xác nhận, focus về nút quản lý đang hiện. [Luồng xóa của tác giả](../publication/author-web.md#xóa-tác-phẩm-692-810).
- Đối chiếu khi bảng đóng, ô Chủ đề trống, có gợi ý, không có kết quả, đủ ba chủ đề, lỗi và
  khi mở quản lý/xác nhận. Kiểm cả giao diện sáng/tối với chữ 100%/200%.
  Kiểm riêng trạng thái bàn phím, bảo toàn EditorView và nội dung bản thảo.

## Focus trên mặt viết (#526)

Trong `/desk/{id}`, mặt giấy có một vùng nhập Markdown.

| Vùng | Khi đặt con trỏ bằng chuột hoặc bàn phím |
| --- | --- |
| Markdown · Nội dung | Một EditorView giữ selection và caret. Caret là chỉ báo focus duy nhất của vùng nội dung, không có vạch lề. Chỉ H1 cấp gốc có chữ ở khối đầu tiên làm tên tác phẩm theo VDR-DOCUMENT-SOURCE-FORMAT@r4. |
| Markdown · Nội dung trống ([#1008](https://github.com/loveoverflowcom/vink/issues/1008)) | Runtime EditorView hiện một dòng gợi ý duy nhất “# Tiêu đề bài viết” (bỏ dòng gợi ý viết thứ hai theo góp ý 18/12/2026), bằng chữ đọc màu `on-surface-variant`, bắt đầu tại line box đầu và tự xuống dòng trong khổ giấy. Gợi ý là lớp phủ `aria-hidden` nằm ngoài vùng contenteditable. Widget placeholder của CodeMirror bị Chrome tính vào value của textbox nên không dùng. Tên truy cập vẫn là “Nội dung”, value rỗng. Gợi ý không vào source, không được lưu, không thành tiêu đề và không vượt `MISSING_H1`. Ký tự đầu, kể cả lúc soạn IME, làm gợi ý ẩn mà caret và composition giữ nguyên; xóa hết chữ thì gợi ý trở lại. Câu gợi ý là đề xuất, chủ sản phẩm chốt trong PR. |

Vùng nội dung không có vạch lề: theo góp ý của chủ sản phẩm ngày 20/12/2026, vạch cạnh dòng đầu
dễ bị nhầm với caret. Caret gốc theo điểm gõ, dùng màu primary của theme và là chỉ báo focus; kích
thước text giữ nguyên lúc Tab, chạm hoặc click. Thiếu tiêu đề H1 nêu lỗi tại
`#editor-body-title-error`. Nội dung thiếu giữ liên kết đến thông báo lỗi. Forced-colors dùng viền focus hệ thống.
Vạch lề của [#613](https://github.com/loveoverflowcom/vink/issues/613), [#709](https://github.com/loveoverflowcom/vink/issues/709) và [#842](https://github.com/loveoverflowcom/vink/issues/842) đã được bỏ.

## Delta đối với nút con mắt trong r4

Bỏ nút con mắt và hộp thoại Xem trước bản nháp. Markdown Live Preview vẫn nằm ngay trong
EditorView. Reader và màn kiểm duyệt vẫn
render snapshot đúng quyền. Nháp riêng và snapshot kiểm duyệt giữ quy tắc không tính lượt xem
([PUB-01, VIEW-05](../../product/requirements.md)).

## Bằng chứng

Kiểm kê control đã bỏ của #476 và lượt chạy: [bản tại `97c59f88`](https://github.com/loveoverflowcom/vink/blob/97c59f884ef8eb1590143c6845d38bbd83d5aba1/docs/domains/writing/editor-layout.md#kiểm-kê-dọn-legacy-476).
`VDR-EDITOR-R4@r1` giữ `PENDING` cho tới khi có signoff đúng revision.
