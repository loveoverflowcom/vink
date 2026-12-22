# Chất lượng UX: rubric, mốc thị giác và vòng review có điểm dừng

Sở hữu bốn thứ: **rubric** (§1), **phân loại mốc thị giác** (§2), **ngân sách vòng sửa** (§3) và **bảng kết quả theo
chiều** (§4); §5 nói mức bắt buộc. Mở đúng mục cần dùng, sửa nhỏ chỉ cần dòng rubric liên quan. Đây không phải thang điểm
thẩm mỹ và không tự duyệt thiết kế. Lập ngày 12/11/2026 cho [#174](https://github.com/loveoverflowcom/vink/issues/174).

Bố cục và invariant của tác vụ nằm trong LayoutSpec; hợp đồng tương tác ở [Interaction UX](interaction-ux.md); token, chữ và
màu ở [Hệ thiết kế](design-system.md); mốc đã duyệt ở [sổ mốc thị giác](../../../../docs/design-system/visual-anchors.md).

## 1. Rubric theo loại trải nghiệm

Chọn dòng áp dụng cho vùng đang làm; “không áp dụng” là câu trả lời hợp lệ và không chấm một điểm chung cho cả màn. Chỉ
dùng con số mà owner đã công bố (tương phản và vùng chạm trong [EXTENDING](../../../../packages/ui-system/EXTENDING.md) và
[components](../../../../packages/ui-system/shared/components.md), giá trị trong `tokens.json`) hoặc invariant có đơn vị,
dung sai và lý do trong LayoutSpec. Tỷ lệ khoảng trắng hay line-height lấy từ một ví dụ không phải luật toàn ứng dụng.

### 1.1 Tác vụ và phân cấp

| Câu hỏi | Đạt | Không đạt | Cách kiểm |
| --- | --- | --- | --- |
| Biết đang ở đâu và việc tiếp theo? | Tiêu đề nêu hậu quả, nội dung nói phần bị ảnh hưởng | “Xác nhận” chung chung; lý do nằm trong tooltip | Mở ảnh đúng state, đọc theo cây của spec |
| Có đúng một điểm nhấn chính? | Một hành động chính nổi hơn; phụ tonal/text | Hai nút cùng mức nhấn; hành động phá hủy lẫn với lựa chọn an toàn | So với `Hierarchy`. Geometry đạt không trả lời câu này |
| Hành động, nội dung, metadata tách tầng? | Tên bài > tác giả > ngày/nhãn; trạng thái có chữ và icon | Byline, nhãn, CTA cùng cỡ cùng màu; trạng thái chỉ bằng màu | Ảnh hai theme, role màu đã resolve |
| Control trông thao tác được và có tên? | Nhãn tiếng Việt ngắn; vùng chạm theo contract | Icon trần không tên; link như chữ thường; disabled không có lý do nhìn thấy | Source và cây accessibility |

### 1.2 Bố cục, chữ tiếng Việt và surface

| Câu hỏi | Đạt | Không đạt | Cách kiểm |
| --- | --- | --- | --- |
| Khoảng cách nhóm theo nghĩa? | Trong nhóm nhỏ hơn giữa nhóm; bước lấy từ scale token | Mỗi chỗ một khoảng; mọi vùng thành card/pill ngang mức nhấn | Đối chiếu token; đo anchor khi nghi ngờ |
| Chữ Việt nguyên dấu, xuống dòng tự nhiên? | Dấu chồng và dấu nặng không bị cắt; khổ thơ giữ nguyên | Chiều cao cố định cắt dấu; `break-all`; ellipsis che thông tin thiết yếu | Mẫu NFC/NFD trên render thật với font đã tải, không phải fallback |
| Màu và surface theo vai trò? | Nền phân tầng theo tier; lỗi dùng role lỗi kèm chữ | Tertiary làm lỗi; viền trang trí thường trực; hex riêng ở consumer | Role token; tương phản đo trên màu đã resolve |
| Mật độ hợp tác vụ? | Reader/editor yên; danh sách khám phá hữu hạn | Bảng số liệu lấn vùng đọc; dòng nào cũng có huy hiệu | Mức Expression của bề mặt |
| Focus và lỗi có chỗ để hiện? | Vòng focus không bị clip; lỗi cạnh field, có tóm tắt khi form dài | `overflow` cắt vòng focus; lỗi đẩy hành động chính ra xa | Ảnh state focus/error và thao tác bàn phím |

### 1.3 Luồng thật

Cần thao tác hoặc test trên đúng host; một PNG không trả lời được.

| Câu hỏi | Đạt | Không đạt |
| --- | --- | --- |
| Phản hồi ngay khi thao tác? | Pressed/focus/pending xuất hiện trước kết quả | Nút im tới khi request xong; bấm lần hai gửi hai lần |
| Chờ, lỗi, phục hồi tách nhau? | Loading khác empty khác error; thử lại giữ chữ đã nhập | Lỗi trông như “không có nội dung”; retry xóa bản nháp |
| Back/cancel có một đường rõ? | Escape, bấm ngoài (khi cho phép), Hủy và Back hệ thống đóng lớp trên cùng trước | Chỉ đóng được bằng một cử chỉ; Back rời trang khi dialog còn mở |
| Chữ, caret, vị trí cuộn được giữ? | Đổi theme, refresh ngầm hay đóng overlay không mất gì | Remount input; nhảy về đầu trang; cướp focus |
| Có thao tác thay thế và reduced motion? | Cử chỉ có nút/phím tương đương; vòng lặp dừng ở khung có nghĩa | Chỉ vuốt mới làm được; chờ animation mới commit |
| Ranh giới IME/native được nêu? | Báo riêng composition giả lập, IME hệ điều hành, TalkBack/VoiceOver | Suy native PASS từ JVM Desktop hoặc từ ảnh |

### 1.4 Hai mục tiêu: 100% và 200%

- **100% là mục tiêu bố cục:** nhịp, cân bằng và phân cấp theo spec và mốc.
- **200% là mục tiêu accessibility/reflow và vẫn phải có hierarchy:** giữ thứ tự đọc, hành động chính còn nhận ra được,
  không tràn ngang, không chồng chữ, không mất thông tin hay hành động. Cuộn dọc dài hơn là chấp nhận được.
- Dialog, sheet hay panel dài hơn khung ở 200% vẫn mở ra thấy tiêu đề; focus ban đầu không kéo qua khỏi nó và mọi hành động
  tới được bằng cuộn.
- Không giảm font scale, cắt chữ, thu nhỏ ảnh hay ẩn nội dung để ảnh 200% giống ảnh 100%.
- Báo hai mục tiêu riêng và ghi cơ chế tăng chữ: preview Web đổi root font-size, CMP dùng multiplier của host; cả hai không
  thay browser zoom, Dynamic Type hay OS font scale.

## 2. Mốc thị giác có provenance

| Loại | Dùng để | Không chứng minh | Phải ghi |
| --- | --- | --- | --- |
| **Concept** | Định hướng hình ảnh và ý tưởng | Implementation, tính khả thi từng pixel, tương phản | Nguồn, ngày, ai chọn, phần do công cụ tạo sinh |
| **Style anchor** | Ngôn ngữ thị giác đã duyệt cho một archetype: nhịp, phân cấp, tầng nền | Giống pixel ở màn hay scenario khác | Người duyệt và lời duyệt, revision/SHA, renderer, theme, font thật, constraints, phạm vi áp dụng và không áp dụng |
| **Regression baseline** | Bắt thay đổi ngoài ý muốn ở đúng scenario, renderer và môi trường | Chất lượng thẩm mỹ; renderer hay môi trường khác | Scenario ID, môi trường render, hash; lý do và người duyệt mỗi lần thay |

- Mốc chỉ là `approved` khi [sổ mốc](../../../../docs/design-system/visual-anchors.md) ghi vậy kèm lời duyệt của chủ sản
  phẩm; còn lại là `candidate` hoặc `unknown`. Trong manifest capture, `approved` ứng với
  `references[].authority = confirmed`.
- Agent đề xuất ứng viên, chủ sản phẩm duyệt. Không tự gọi screenshot hiện tại là golden, không chọn ảnh đẹp nhất thay
  người dùng, không dùng render bằng font fallback làm mốc.
- Anchor của màn khác chỉ hướng dẫn nhịp và phân cấp, không so pixel.
- Thay baseline cần lý do, người duyệt và giữ bản cũ trong lịch sử. Hết ngân sách sửa không phải lý do.
- Chưa có mốc thì vẫn review theo LayoutSpec và rubric, ghi `fidelity: NO_APPROVED_REFERENCE` cùng giới hạn.

## 3. Vòng xử lý có ngân sách và điểm dừng

Dùng khi sửa theo findings của review hoặc khi một lỗi thị giác cần hơn một lần thử. Sửa một control đã rõ nguyên nhân chỉ
cần một vòng với check nhỏ, không lập log.

1. **Chốt tiêu chí của lượt:** spec/revision, dòng rubric, ma trận scenario, mốc và trạng thái duyệt, danh sách finding,
   SHA xuất phát. Đổi tiêu chí là mở lượt mới.
2. **Chọn nhóm lỗi:** mức cao trước, gom theo nguyên nhân đã xác minh, sửa ở owner nhỏ nhất.
3. **Render lại đúng scenario** (fixture, state, viewport, theme, text scale, chuỗi thao tác), mở ảnh và metadata mới trước
   khi đọc lời tự đánh giá, rồi ghi từng finding là `fixed`, `still`, `new` hoặc `regressed`.
4. **Giữ điểm tốt đã kiểm** bằng commit/SHA và bằng chứng. Vòng sau tệ hơn thì quay về bằng thay đổi có chủ đích của mình;
   không reset công việc của người khác, không xóa lịch sử findings.

**Ngân sách (chính sách pilot, có thể đổi sau khi có số đo):** tối đa **hai vòng sửa có tái render** cho một phạm vi. Dừng
sớm khi:

- finding đã `fixed` quay lại, hoặc sửa A làm hỏng B rồi ngược lại;
- số finding mức Cao trở lên không giảm sau một vòng;
- tiêu chí, mốc, fixture hoặc baseline bị đổi giữa lượt để kết quả dễ đạt hơn.

Khi dừng, giữ phiên bản tốt nhất **đã kiểm** và delta; phần còn lại vẫn là FAIL hoặc gap. Hết ngân sách không thành PASS,
không tự nâng trần, không tự nhận baseline mới. Phân loại:

- `NEEDS_HUMAN_DESIGN_DECISION`: spec và mốc mâu thuẫn, hai phương án đều hợp spec, lựa chọn thuần thẩm mỹ hoặc cần duyệt
  mốc. Nêu đúng câu hỏi cùng các phương án đã thử và ảnh của chúng. Ví dụ tăng khoảng cách sửa F-01 làm nút rơi khỏi panel
  ở 200%, giảm lại thì F-01 quay lại: hỏi “xếp dọc nút hay cho panel cuộn”, không thử con số thứ ba.
- `BLOCKED`: thiếu runtime/thiết bị, lỗi công cụ hoặc lỗi thuộc owner khác. Nêu prerequisite và lệnh tiếp tục.

**Mức độc lập:** cùng một agent sửa rồi review thì ghi `self-review`. Chỉ gọi `independent` khi người hoặc agent khác, không
dùng kết luận của người sửa, thực hiện. Không ghi PASS chỉ vì người sửa báo PASS.

## 4. Bảng kết quả theo chiều

Bàn giao UI tách ít nhất năm chiều. Mỗi ô ghi scenario/target, `PASS`, `FAIL`, `NOT_RUN` hoặc `UNSUPPORTED`, và giới hạn. Lỗi
cục bộ ghi target một lần và gộp các chiều dùng chung bằng chứng vào một dòng.

| Chiều | Trả lời câu hỏi | Bằng chứng tối thiểu | Không suy ra từ |
| --- | --- | --- | --- |
| Functional | Tác vụ chạy đúng nghĩa sản phẩm | Test hoặc thao tác trên đúng target | Ảnh |
| Geometry | Invariant của spec có giữ | Số đo anchor hoặc assertion của runner | Cảm giác “trông ổn” |
| Visual | Rubric §1.1–1.2 và mốc (nếu có) | Ảnh sạch đã mở, đúng scenario | Geometry đạt; ảnh chưa mở |
| Accessibility/Responsive | 200%, màn hẹp, tên control, focus, tương phản | Ảnh 200%/hẹp, tương phản đã đo, cây accessibility | Ảnh 100%; tên token |
| Interaction | Hợp đồng tương tác | Thao tác hoặc timed frames trên đúng host | Một PNG; Desktop thay native |

`UNSUPPORTED` cần lý do năng lực thật của target; thiếu thiết bị là `NOT_RUN`. Geometry `FAIL` chặn kết luận đạt nhưng vẫn
phải mở ảnh để chẩn đoán. Tách các lớp bằng chứng: source đã đọc (`SOURCE_INSPECTED`), ảnh đã chụp (`RENDER_CAPTURED`), ảnh
đã mở (`SCREENSHOT_INSPECTED`), thao tác đã chạy (`INTERACTION_TESTED`), screen reader có tên đã dùng (`SCREEN_READER_WALKED`).
`Đã lưu` được xác nhận bằng đọc lại sau reload, không bằng dòng chữ trong ảnh. Sửa xong tài liệu hay skill
không đồng nghĩa giao diện đã nghiệm thu.

## 5. Mức bắt buộc hiện tại

Review theo tài liệu này ở mức **khuyến nghị có gap hiển thị** (pilot #174): thiếu bằng chứng thì ghi `NOT_RUN`/gap trong bàn
giao, không chặn merge tự động và không ghi thành PASS. Biến thành gate bắt buộc theo vùng UI là quyết định của chủ sản phẩm
sau khi pilot có số liệu về lỗi bắt được, bỏ sót và chi phí; đề xuất gate mới phải nêu phạm vi áp dụng và chi phí.

Bằng chứng bắt buộc của AC trong nhiệm vụ và tiêu chí UX pilot là hai lớp khác nhau: không biến pilot thành merge gate toàn
cục, cũng không lấy trạng thái pilot để miễn một AC bắt buộc chưa đạt.
