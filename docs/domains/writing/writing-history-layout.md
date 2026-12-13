# LayoutSpec R9 · Lịch sử sáng tác trong Editor

Đây là hướng giao diện được chọn cho [R9 · Lịch sử sáng tác](writing-history.md). Thời hạn, hạn mức,
quyền, giao dịch và dọn dữ liệu tiếp tục theo đặc tả đó và
[VDR-WRITING-HISTORY@r1](../../decisions/proposals/editor/VDR-WRITING-HISTORY.r1.toml).
Tài liệu này chỉ quy định cách Editor trên Product Web trình bày và gửi ý định.

| Chiều | Phạm vi |
| --- | --- |
| Thiết kế | Ngày 13/12/2026, chủ sản phẩm chọn “Chốt hướng B với các chỉnh sửa này rồi soạn LayoutSpec”. Đây là lựa chọn hướng giao diện, không phải signoff một revision quyết định. Chưa có mốc hình được duyệt. |
| Triển khai | Đã có [thành phần Leptos](../../../packages/ui-system/patterns/leptos/src/writing_history.rs) và [Preview](../../../apps/vink-preview/leptos/src/writing_history.rs). App và Product Web vẫn ở mức `NOT_IMPLEMENTED`. |
| Mốc tham chiếu | [Concept trên Claude design](https://claude.ai/artifact/M4CBi5pMXWU7YqYSXN7z2H): Editor Tập trung, điểm vào, dialog đọc, xác nhận nội tuyến, chữ chưa lưu, xung đột, lịch sử tắt, danh sách và chi tiết trên màn hẹp. Concept định hướng, chưa duyệt, dữ liệu mẫu. |
| Bằng chứng | Đối chiếu nguồn tại [93e40e08](https://github.com/loveoverflowcom/vink/commit/93e40e08ae1e1c9c793cdb449df1acd1b51e1c46). Các ca ở cuối là kế hoạch kiểm. |

## Tinh thần

Lịch sử sáng tác là **lật lại những trang bản thảo cũ**, không phải quản lý phiên bản. Nó giúp tác giả
dám thử cách viết khác, tìm lại một khổ đã bỏ và quay lại mà không mất bản đang viết. Nội dung tác giả
đang đọc là điểm nhấn duy nhất. Dùng M3 Expressive ở mức thấp đến vừa qua phân cấp, hình khối và
chuyển động. Không dùng timeline có đường nối, card lồng card, gradient, nhiều chip màu, avatar hay số
phiên bản kỹ thuật như `v17`.

## Lựa chọn đã chốt

| Mã | Vấn đề | Hướng dùng | Đánh đổi và căn cứ |
| --- | --- | --- | --- |
| CHOICE-01 | Điểm vào | Nút “Lịch sử sáng tác” trong nội dung **Chi tiết lưu** | Chi tiết lưu có mặt ở bố cục thường, Tập trung và màn hẹp chỉ còn icon. Nó vẫn là disclosure giải thích (#1007), không thành menu. Không thêm nút thường trực trên thanh đầu. |
| CHOICE-02 | Bề mặt | Dialog lớn hai vùng khi rộng, toàn màn hình hai bước khi hẹp. Không route riêng | Giữ đủ chỗ đọc thơ và tìm mốc mà không rời bài. Modal làm Editor phía sau bất động. Vì vậy muốn chép một khổ, tác giả chép, đóng rồi dán. Đây là đánh đổi có chủ đích so với panel bên. Trang riêng bị loại vì làm gián đoạn mạch viết. |
| CHOICE-03 | Hoàn tác | Bắt đầu lịch sử Undo mới sau khi App xác nhận khôi phục | Điều kiện khôi phục buộc mọi chữ đã lưu, còn bản trước khôi phục nằm trong mốc an toàn. Nếu chỉ mở rồi đóng lịch sử thì giữ nguyên Undo, IME, vùng chọn và vị trí con trỏ. |
| CHOICE-04 | Xem trước | Mặc định là bản trình bày dễ đọc. Với Markdown có thêm **Nguyên văn** để chép đúng cú pháp | Mặc định không có cú pháp, nên chỉ có một cách hiện. Cả hai cách đều chọn và chép được bằng chuột lẫn bàn phím. |
| CHOICE-05 | Lưu được nhưng thiếu mốc | Cảnh báo nhẹ: chấm trên icon Chi tiết lưu, một dòng trong Chi tiết lưu, thông báo trợ năng một lần | Không biến kết quả thành lỗi lưu nháp, vẫn giữ chính sách thanh lưu yên lặng. |
| CHOICE-06 | Xác nhận | Xác nhận **ngay trong dialog lịch sử** cho khôi phục và tắt lịch sử | `Dialog` chỉ cho mở một dialog mỗi lúc (UIS-04). Thanh cuối đổi thành vùng xác nhận thay vì mở dialog chồng. |
| CHOICE-07 | Giờ của mốc | Dòng danh sách hiện **giờ lưu bản**. Phần chi tiết hiện cả giờ lưu và giờ giữ lại | Chữ trong mốc là bản đã lưu trước lần sửa. Nếu chỉ hiện giờ chụp mốc, tác giả dễ hiểu nhầm đó là chữ ở thời điểm ấy. |
| CHOICE-08 | Nhãn lý do | Mốc thường không có nhãn. Chỉ ghi “Trước khi khôi phục” và “Trước khi đổi định dạng” | Mốc thường đến từ cả lưu thủ công lẫn tự lưu, nên “Tự động” sai nghĩa. |
| CHOICE-09 | Nút Back | Khi đang mở, Back đi ngược bước trong dialog rồi đóng, không rời trang | Rust giữ lịch sử điều hướng. Mục lịch sử trình duyệt của dialog được xử lý trước guard rời trang. |

## Cây vùng

```text
Screen #editor /ban-viet/{id} — bố cục thường hoặc Tập trung
  Region #editor-toolbar — thanh lưu hiện có
    Region #save-slot — readout, ô hành động lưu
    Region #editor-save-details — disclosure “Chi tiết lưu”, icon thông tin (+ chấm khi thiếu mốc)
      Region #save-details-status — “Trạng thái lưu. …” hiện có
      Region #save-details-checkpoint-note — chỉ khi thiếu mốc: “Đã lưu bản nháp, nhưng chưa tạo được mốc lịch sử.”
      Region #writing-history-entry — nút Text, icon History, “Lịch sử sáng tác”

Overlay #writing-history — Dialog lớn (rộng) / toàn màn hình (hẹp), tên “Lịch sử sáng tác”
  Row #history-header — tiêu đề · ⋮ Tùy chọn lịch sử · ✕ Đóng
    (hẹp, bước chi tiết: ← Danh sách thay cho tiêu đề; ✕ vẫn còn)
  Grid #history-body — rộng: [#history-list | #history-reader]; hẹp: một vùng theo bước
    Region #history-list — danh sách mốc theo ngày lưu (giờ địa phương)
      Region #history-group-{ngày} — tiêu đề nhóm: Hôm nay / Hôm qua / 12/12/2026
        Row #history-item-{CheckpointId} — giờ lưu · nhãn an toàn nếu có · chỉ báo định dạng khác
      Region #history-list-note — “Giữ tối đa 30 ngày” · mở để xem hạn mức
    Region #history-reader — bản đang xem, chỉ đọc
      Region #history-reader-meta — tiêu đề bài của mốc · “Lưu 20:10 hôm nay · Tạo mốc 20:40”
        · “Giữ tối đa đến 12/01/2027” · cảnh báo khác định dạng
      Row #history-reader-mode — chỉ Markdown: segmented “Bản trình bày | Nguyên văn”
      Region #history-reader-text — chữ Literata, giữ khổ thơ, cuộn riêng, chọn/chép được
  Region #history-footer — một trong các dạng:
    #history-footer-restore — lý do chưa thể khôi phục (nếu có) · nút Filled “Khôi phục bản này”
    #history-footer-confirm — câu xác nhận · Hủy · Khôi phục
    #history-footer-disable — câu xác nhận tắt · Hủy · Tắt và xóa lịch sử
    #history-footer-pending — “Đang khôi phục…” / “Đang kiểm tra lại bản nháp…”
  Region #history-enable — thay #history-body khi lịch sử đang tắt
  Region #history-status — live region polite của dialog
```

Thứ tự DOM theo cây. Trên màn hẹp, `#history-list` và `#history-reader` là hai bước của cùng một
bề mặt, không phải hai dialog.

Ở bước chi tiết dưới 760 px, thanh đầu có mũi tên về danh sách, giờ lưu, ⋮ và nút đóng.
Ngày lưu mở ra giờ tạo mốc và hạn lưu. Hai nút **Đọc / Gốc** nằm cùng hàng trong một nhóm bo tròn,
không viền. Tên trợ năng cho biết đâu là bản trình bày và đâu là nguyên văn Markdown. Nếu dòng
đầu của bản gốc đã là nhan đề, chỉ hiện nhan đề một lần. Cảnh báo đổi định dạng nằm cạnh nút
**Khôi phục** khi có thể khôi phục. Khi xác nhận, câu hỏi nêu rõ định dạng mới.

## Bố cục

**Kích thước.** Rộng từ 760 CSS px trở lên (breakpoint shell hiện có trong `vink-ui.css`), dialog rộng
`min(68rem, 100vw − 2 × overlay-gutter)`, cao tối đa 85dvh. Cột danh sách 17,5rem, co về 15rem khi
thiếu chỗ. Vùng đọc chiếm phần còn lại, dòng chữ dài tối đa bằng dòng Reader như mặt giấy
([#1013](editor-layout.md#độ-dài-dòng-so-với-reader-1013)). Dưới 760 CSS px, dialog phủ kín màn hình
và giữ safe-area. Tiêu đề dài xuống dòng, không cắt dấu.

**Cuộn.** Danh sách và vùng đọc cuộn độc lập. Thanh đầu và thanh cuối đứng yên trong dialog. Vùng
đọc có `tabindex=0` và tên trợ năng “Nội dung bản lưu lúc …” để bàn phím cuộn được. Không cuộn
ngang ở 320 CSS px với chữ 200%. Trên màn hẹp, thông tin mốc và bản thảo dùng chung một
vùng cuộn. Hai nút xác nhận luôn nằm cạnh nhau, bên dưới phần lời có thể cuộn. Dòng thơ dài xuống dòng theo `pre-wrap`, kể cả ở Nguyên văn.

**Phân cấp.** Nội dung bản đang đọc là vùng nhấn duy nhất. Danh sách dùng chữ giao diện cỡ body,
nhóm ngày dùng label `on-surface-variant`. Mỗi trạng thái chỉ có một nút Filled hoạt động. Khi đang
đọc, đó là “Khôi phục bản này”. Khi chưa thể khôi phục, đó là hành động gỡ chặn (“Lưu” hoặc “Xử lý
xung đột”), còn “Khôi phục bản này” ở trạng thái disabled. Khi xác nhận, đó là “Khôi phục” hoặc “Tắt
và xóa lịch sử”, với Hủy là nút Text đứng trước.

**Màu và hình khối.** Sáng và tối dùng chung cấu trúc.

| Vai trò | Token hiện có |
| --- | --- |
| Nền dialog | `surface-container-high` theo `Dialog` hiện có |
| Cột danh sách | Nằm thẳng trên nền dialog, không viền, không thẻ |
| Vùng đọc | `bg-content` như mặt giấy Editor, bo `radius-card`, tách khỏi nền dialog bằng sắc độ. Dùng khoảng trắng dưới tiêu đề và nền màu cho chế độ đọc đang chọn. Giữ viền focus bàn phím |
| Mốc đang chọn | `primary-fixed` / `on-primary-fixed`, `radius-full`, vạch đầu dòng `on-primary-fixed` và `aria-current`. Không dùng `secondary-container`: ở theme sáng nó chỉ đạt 1,02:1 so với nền dialog. `primary-fixed` đạt 1,21:1, nên vạch đầu dòng là chỉ báo chính |
| Vùng xác nhận | Nền `primary-fixed`, chữ và nút Hủy `on-primary-fixed`. Chữ `primary` trên nền này chỉ đạt 4,48:1 |
| Chữ phụ, nhóm ngày, hạn | `on-surface-variant` |
| Cảnh báo khác định dạng, thiếu mốc | icon `Warning` cỡ nhỏ và chữ, không đổi nền |
| Bo góc dialog | `radius-xl` khi rộng, 0 khi toàn màn hình |

Font: Be Vietnam Pro cho giao diện, Literata cho chữ trong vùng đọc. Contrast phải đo lại vì đúng
tên token chưa chứng minh tương phản.

**Chuyển động.** Mở và đóng theo `Dialog`. Trên màn hẹp, bước danh sách sang chi tiết trượt ngang
ngắn. Khi giảm chuyển động thì chỉ đổi tức thì. Đổi mốc trên màn rộng không có hiệu ứng ngoài đổi
nội dung, giữ vị trí cuộn của danh sách.

## Trạng thái

| Trạng thái từ App hoặc Editor | Cách hiện |
| --- | --- |
| Bài chưa có WorkId | Không hiện `#writing-history-entry`. |
| Đang tải danh sách | Giữ khung dialog, danh sách hiện chỉ báo tải nhẹ. Không dựng mốc giả. |
| Lịch sử đang tắt | `#history-enable`: “Giữ lại những bản viết trước” · “Máy chủ giữ bản nháp cũ tối đa 30 ngày. Chỉ bạn xem được. Tắt sẽ xóa lịch sử bài này.” · nút Filled “Bật lịch sử sáng tác”. Không minh họa lớn, không có ⋮. |
| Đã bật, chưa có mốc | “Chưa có bản lưu trước”. Vùng đọc trống, không có thanh cuối. |
| Có mốc | Chọn mốc mới nhất khi mở trên màn rộng. Màn hẹp mở ở bước danh sách. |
| Mốc khác định dạng | Dòng danh sách có chữ “Markdown” hoặc “Mặc định” đứng sau giờ. Vùng đọc có cảnh báo “Khôi phục sẽ đổi định dạng nháp sang Markdown.” Trên màn hẹp, cạnh nút khôi phục ghi “Đổi sang Markdown”. |
| Mốc giống nháp hiện tại | Editor so tài liệu của mốc với nháp đã lưu. Hiện “Trùng với bản nháp hiện tại.” một lần cạnh nút Khôi phục bị vô hiệu hóa. Kết quả `unchanged` từ App hiện cùng câu này. |
| Chưa thể khôi phục: IME đang soạn, chữ hoặc thẻ chưa lưu, đang lưu | Thanh cuối hiện “Cần lưu nháp trước.” · nút Filled “Lưu” gọi đúng owner lưu hiện có, kết quả hiện ngay trong dialog. Đang lưu thì nút ở trạng thái chờ. |
| Chưa thể khôi phục: xung đột chữ hoặc thẻ | “Bản nháp đã thay đổi ở nơi khác.” · nút “Xử lý xung đột” đóng lịch sử rồi chuyển sang luồng xung đột hiện có. |
| Xác nhận khôi phục | `#history-footer-confirm`: “Khôi phục bản này? Nháp cũ được giữ. Thẻ và bản đăng không đổi.” · Hủy · Khôi phục. |
| Đang khôi phục | Chặn đóng dialog (`block_dismiss`), chặn đổi mốc và chặn ⋮. Editor vẫn bất động sau modal. |
| Khôi phục xong | Đóng dialog và disclosure. Editor thay tài liệu bằng trạng thái CodeMirror mới (Undo mới), đặt con trỏ ở đầu nội dung hoặc ô tiêu đề Mặc định. Thông báo một lần “Đã khôi phục bản lưu lúc 20:10.” |
| Chưa rõ kết quả (mất phản hồi) | `#history-footer-pending`: “Đang kiểm tra lại bản nháp…”. Editor đọc lại nháp. Nếu đúng phiên bản dự kiến cộng một thì coi là xong. Nếu không thì báo xung đột hoặc lỗi. Phản hồi đến muộn không thay chữ mới hơn. |
| Xung đột khi khôi phục | “Nháp đã thay đổi ở nơi khác. Chưa khôi phục.” · “Xử lý xung đột”. |
| Mốc hết hạn, ra ngoài hạn mức hoặc không tìm thấy | “Bản viết này không còn trong lịch sử.” Tải lại danh sách và chọn mốc mới nhất còn lại. |
| Lịch sử bị tắt hoặc đổi thế hệ ở tab khác | “Lịch sử của bài này vừa thay đổi ở nơi khác.” Tải lại. Nếu đã tắt thì chuyển sang `#history-enable`. |
| Lỗi tải danh sách hoặc mốc (`unavailable`) | “Chưa tải được lịch sử.” · “Thử lại”. Không hiện như danh sách rỗng. |
| Phiên hết hạn hoặc mất quyền | Đóng dialog, bỏ dữ liệu lịch sử trong bộ nhớ, giao cho luồng phiên hiện có. |
| Xác nhận tắt | Mở từ ⋮ → “Tắt lịch sử sáng tác”. `#history-footer-disable`: “Xóa lịch sử của bài này? Bản nháp và các bản đã gửi vẫn giữ nguyên.” · Hủy · Tắt và xóa lịch sử. Xong thì chuyển sang `#history-enable`. |
| Lưu được nhưng thiếu mốc (CHOICE-05) | Chấm trên icon Chi tiết lưu, dòng `#save-details-checkpoint-note`, thông báo một lần. Mất đi khi một lần lưu sau trả kết quả mốc không lỗi. Thanh lưu vẫn yên lặng. |

## Tương tác, bàn phím và IME

- **Mở.** Enter, Space hoặc chạm “Lịch sử sáng tác”. Trên màn rộng, focus vào mốc đang chọn. Trên
  màn hẹp, focus vào tiêu đề dialog. Mở và đóng không ghi gì, không tạo phiên bản.
- **Thứ tự Tab.** Thanh đầu (⋮, ✕) → danh sách → chế độ xem (nếu có) → vùng đọc → thanh cuối.
  Mỗi mốc là một nút trong danh sách. Mốc đang chọn mang `aria-current="true"`. Mũi tên lên/xuống
  chuyển giữa các mốc trong danh sách và cập nhật vùng đọc trên màn rộng.
- **Màn hẹp.** Chọn mốc thì sang bước chi tiết và focus vào thông tin mốc. “← Danh sách” hoặc Back
  quay về danh sách, trả focus đúng mốc và giữ vị trí cuộn. Back ở bước danh sách đóng dialog.
- **Đóng.** Escape, ✕ hoặc Back trả focus về nút “Lịch sử sáng tác”, disclosure Chi tiết lưu vẫn mở.
  Đang ở vùng xác nhận thì Escape chỉ hủy xác nhận và trả focus về nút đã mở xác nhận.
- **IME và chữ chưa lưu.** Chỉ mở khi Editor đã nhận sự kiện kết thúc soạn. Nếu bấm vào Chi tiết
  lưu trong lúc soạn thì đợi sự kiện này rồi mới cho dialog lấy focus. Mở và đóng lịch sử không đụng
  vào EditorView, vùng chọn, Undo hay dữ liệu chưa lưu.
- **Tập trung.** Mở lịch sử không thoát Tập trung. Đóng dialog trả về đúng bố cục trước đó. Luồng
  “Xử lý xung đột” theo owner hiện có, kể cả việc trở lại bố cục thường khi owner đó yêu cầu.
- **Hai tab.** Mọi lệnh mang thế hệ và phiên bản dự kiến. Một tab khôi phục thì tab kia nhận xung
  đột chữ ở lần lưu kế tiếp qua dialog xung đột hiện có. Nếu tab kia chọn lưu đè, bản trước khôi phục
  vẫn ở mốc an toàn, nhưng chữ vừa khôi phục chỉ thành mốc khi đủ điều kiện mốc thường.
- **Riêng tư.** Không đưa CheckpointId hay toàn văn vào URL, HTML dựng sẵn, lưu trữ cục bộ hoặc log.
  Mục lịch sử trình duyệt của dialog chỉ là state không chứa nội dung.

## Trạng thái App cần trả về

Tên dưới đây là tạm, chốt ở hợp đồng JSON/Protobuf theo [đặc tả R9](writing-history.md#hợp-đồng-và-giao-dịch-đề-xuất).

| Ý định | Kết quả Web cần phân biệt |
| --- | --- |
| Xem danh sách | `disabled` · `enabled` kèm thế hệ và các mốc (ID, `source_saved_at`, `captured_at`, lý do `regular`/`before_restore`/`before_format_change`, định dạng, hạn tối đa) · `not_found` · `unavailable` |
| Xem mốc | tài liệu (định dạng, tiêu đề, nguồn) · `not_found` (gồm hết hạn, ra ngoài hạn mức, đã tắt) · `unavailable` |
| Bật / tắt | trạng thái và thế hệ sau ghi · `generation_conflict` · `not_found` · `unavailable` |
| Khôi phục | `restored` kèm phiên bản mới · `unchanged` · `version_conflict` · `generation_conflict` · `not_found` · `unavailable`. Mất phản hồi là trạng thái phía Web, giải bằng đọc lại nháp |
| Lưu nháp | thêm kết quả mốc `created` / `skipped` / `failed` cạnh kết quả lưu, để CHOICE-05 không đoán |

## Thành phần cần có

| Thành phần | Owner | Hiện trạng |
| --- | --- | --- |
| Dialog lớn hai vùng, toàn màn hình dưới 760 CSS px, có bước danh sách → chi tiết | `packages/ui-system/leptos` | `DialogKind::Large` giữ tiêu đề và vùng nội dung co giãn. `WritingHistory` điều khiển hai vùng theo bước mà host cung cấp. |
| Slot nội dung phụ và chấm cảnh báo của Chi tiết lưu | `EditorToolbar` trong `packages/ui-system/patterns` | Slot `details_action` và tín hiệu `checkpoint_missing` độc lập với trạng thái lưu. |
| Segmented “Bản trình bày / Nguyên văn” | ui-system | Nhóm nút `aria-pressed` trong vùng đọc của `WritingHistory`. |
| Icon `History`, `ArrowBack`, `Close`, `MoreVert`, `Warning` | `IconName` | Có sẵn. |

Chạy `cargo xtask dev preview`, mở `#screen.editor/default`, chọn tình huống mẫu rồi mở
**Chi tiết lưu → Lịch sử sáng tác**. Nút **Tập trung** thu gọn khung Preview. Đổi kích thước
cửa sổ để kiểm tra dialog toàn màn hình. Chọn mốc 20:10 để đối chiếu concept và 09:45 để
đọc Markdown. Phần giải thích hạn mức mở ngay dưới danh sách.

[Kiểm tra Chrome](../../../apps/vink-preview/leptos/e2e/writing-history.mjs) chạy trong
`cargo xtask verify preview`. Mẫu dùng ô văn bản và các kết quả giả lập. Việc bảo toàn Undo
của CodeMirror, IME thật, quyền truy cập, đồng bộ hai tab và giao dịch khôi phục còn cần
kiểm tra khi tích hợp App. Stylesheet của mẫu chỉ được nạp qua entry Preview.

## Nghiệm thu dự kiến

| Ca | Viewport và chữ | Điều phải đúng |
| --- | --- | --- |
| Mở từ bố cục thường và Tập trung | 1440, 1280, 390, 320 | Tới được bằng bàn phím và chạm. Không thoát Tập trung. Đóng trả focus về nút. |
| Đọc thơ dài và Markdown | 1280, 320 ở 100% và 200% | Giữ khổ thơ, không cuộn ngang, không cắt dấu. Chép được ở cả hai chế độ. |
| Khôi phục thành công | 1280, 390 | Xác nhận trong dialog. Editor có Undo mới. Thẻ, bản đang đăng và bản đã gửi giữ nguyên. |
| Còn chữ chưa lưu, đang gõ IME (Telex/VNI) | 1280, 390 | Không ghi đè. Mở và đóng giữ nguyên chữ đang soạn, vùng chọn và Undo. |
| Xung đột hai tab | 1280 | Tab thua nhận xung đột, không mất chữ, không phản hồi muộn nào thay chữ mới. |
| Mất phản hồi khi khôi phục | 1280 | Đọc lại nháp và báo đúng kết quả. |
| Tắt từ tab khác, mốc hết hạn | 1280, 390 | Báo thay đổi, tải lại, không hiện như rỗng. |
| Sáng và tối, giảm chuyển động | 1280, 390 | Cùng cấu trúc. Đo contrast vùng chọn, chữ phụ và focus. |

Kiểm 100% và 200% riêng. Bản vẽ và ảnh nghiệm thu lưu trên Drive. Preview trên `apps/vink-preview`
dùng fixture riêng, không gọi App thật.
