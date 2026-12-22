# Quy ước mô tả bố cục

Pseudo-markup của Vink, không phải YAML hay schema thực thi. Viết trong code fence `text`; không thêm parser,
compiler hay generator. Cây thụt dòng là bản chính, ghi chú bên ngoài giải thích điều cây chưa nói được.

## Bản rút gọn cho sửa nhỏ

Một đoạn kèm cây vài dòng là đủ. Không đổi cấu trúc thì nói rõ và chỉ mô tả control bị sửa.

```text
Region #editor-bar — trạng thái lưu và thao tác hiện có
  Region #save-status — giữ thông tin cần xử lý
  Region #save-action — nút Lưu
Before → After: [vấn đề đã quan sát hoặc giả thuyết có nhãn → sửa đúng vùng]
Reference/invariant (khi có): [mốc và trạng thái duyệt; điều phải giữ kèm đơn vị/dung sai]
Narrow/theme/state: [wrap/spacing/reflow; token và nghĩa hành động liên quan]
Interaction (khi có): [trigger → immediate feedback → commit/cancel; focus/IME/reduced-motion nếu bị tác động]
Check: [source/render/interaction cần kiểm, chưa chạy thì ghi rõ]
```

## Cây và nguồn

Dùng `Screen`, `Region`, `Row`, `Column`, `Grid`, `Overlay`. Mỗi vùng có `#id` ổn định và mục đích. Thứ tự cây
là thứ tự đọc dự kiến; vị trí thị giác khác thì ghi rõ và giữ DOM/focus hợp lý. Mô tả component bằng vai trò
cho tới khi tìm được owner, và tách tên dự kiến khỏi tên đã có trong source.

Kiểm giá trị ở nguồn hiện hành: [tokens.json](../../../../packages/ui-system/shared/tokens.json), component của
[UI System](../../../../packages/ui-system/README.md#owner-map), trang đang sửa và yêu cầu ở
[miền phụ trách](../../../../docs/domains/README.md). Tiêu chí thẩm mỹ ở
[hệ thiết kế](../../vink-ui-design/references/design-system.md). Kích thước, breakpoint và token đều có nguồn;
phần chưa tồn tại ghi là đề xuất.

## Các hướng để so sánh

Mỗi hướng gồm tên và mục tiêu, cây vùng ngắn, nội dung và CTA chính, cách xuống màn hẹp, cách xử lý **trạng
thái khó chung** và đánh đổi. Chọn trạng thái đó trong brief; không so lỗi tải ở hướng này với rỗng hay
conflict ở hướng khác. Các hướng khác nhau ở phân bổ không gian, thứ tự đọc, vị trí action, mật độ hoặc cách
mở nội dung phụ. Khuyến nghị theo tác vụ. Số lượng theo yêu cầu, mặc định 2–3. State còn lại chỉ bổ sung vào
hướng được chọn.

## Hướng được chọn

Điền theo độ phức tạp. Ghi `không có` khi đó là quyết định bố cục; không bịa state, mốc hay số đo để đủ mẫu.

```text
LayoutSpec: [tên hướng, revision của spec; selected/proposed và người chọn]
Context: [vai trò, tác vụ, surface/route, state; nội dung thật được phép hoặc mẫu]
Intent: [archetype (đọc/viết, dialog/sheet, form/search, danh sách, điều hướng, trạng thái);
  điểm tập trung chính và điều người dùng phải làm được]
Sources: [branch/SHA, dirty inputs, file đã đọc; giả định và gap]
References: [mốc dùng: concept | style anchor | regression baseline, ID/revision và trạng thái
  approved/candidate/unknown; phải giống: …; được đổi: …; hoặc `không có mốc được duyệt`]

Screen #screen — [mục tiêu]
  Column #page — [thứ tự đọc chính]
    Region #heading — [tiêu đề/ngữ cảnh; component hiện có hoặc đề xuất]
    Grid #workspace — [phân bổ không gian]
      Region #main — [nội dung, CTA chính và thao tác phụ]
      Region #support — [thông tin hỗ trợ và cách mở]

Hierarchy: [thứ tự đọc/focus; mức nhấn và lý do; CTA chính có thể đổi theo state]
Sizing: [track co giãn, giới hạn nội dung, spacing token, xử lý title dài]
Responsive: [wide → narrow: giữ/đổi hàng/vị trí/thu gọn; control để mở phần ẩn]
Scroll: [cuộn chính, cuộn riêng, sticky/fixed và lý do; bàn phím có che không]
Overlays: [anchor/trigger, dismiss, focus vào/giữ/trả; bàn phím xuất hiện]
Themes: [light/dark dùng chung cấu trúc; surface/text/action/selected/focus/disabled]
States: [loading/empty/error/pending/success/conflict có liên quan; cách khôi phục]
Interaction: [trigger → phản hồi tức thời → commit/cancel; modality (touch/key/a11y); focus restore;
  insets/keyboard; reduced motion fallback]
Accessibility: [heading/landmark, names, keyboard, reflow/tăng chữ, thứ tự focus]
Invariants: [điều cần giữ và kiểm được: vùng/anchor, phát biểu, đơn vị, dung sai và lý do,
  ngoại lệ có chủ ý]
Compare: [vùng/state/viewport/theme và bằng chứng cần để đối chiếu; mục tiêu 100% và 200% ghi riêng]
```

Light và dark giữ cùng cấu trúc và nghĩa hành động; khác biệt cần lý do. Ánh xạ role sang token thật, tách nền,
chữ, action, selected, focus và disabled. Tên token chưa chứng minh contrast. Trường `Interaction` đầy đủ theo
[hợp đồng tương tác](../../vink-ui-design/references/interaction-ux.md#hợp-đồng-tương-tác).

Bàn giao thì truyền spec đã chọn (nội dung hoặc đường dẫn kèm revision), lý do chọn, acceptance và gap. Chưa có
spec thì trình bày spec là bước đầu của người nhận. Không viết lại spec đã có chỉ để đủ mẫu.

## Mốc tham chiếu và invariant

- **Mốc:** ghi loại và trạng thái duyệt theo
  [Chất lượng UX §2](../../vink-ui-design/references/ux-quality.md#2-mốc-thị-giác-có-provenance). Concept định
  hướng, không cam kết từng pixel. Style anchor của màn khác chỉ ràng buộc phần ghi ở “phải giống”. Regression
  baseline chỉ dùng cho đúng scenario, renderer và môi trường đã duyệt. Thiếu mốc thì spec vẫn review được,
  kết luận fidelity ghi rõ giới hạn.
- **Invariant:** điều spec cam kết và có cách kiểm, ví dụ “`#title` nằm trong vùng nhìn của `#panel` ngay khi
  mở”, “`#title` không bị cắt dấu”, “không cuộn ngang ở 320 CSS px, chữ 200%”. Ghi không gian tọa độ, đơn vị
  (CSS px, dp), dung sai kèm lý do và ngoại lệ có chủ ý (badge chồng mép, vùng chạm lớn hơn hình vẽ, vùng cuộn
  riêng). Số lấy từ một ví dụ không thành luật.
- Phần cần máy kiểm đặt ở assertion của runner/test hiện có và dẫn ID vùng của spec.

## Grid Areas và wireframe tùy nhu cầu

Thêm Grid Areas khi track/span khó hiểu từ cây: số track, tỷ lệ, ma trận màn rộng/hẹp; mỗi hàng cùng số ô, mỗi
area là hình chữ nhật liên tục, ID khớp cây. Wireframe (ví dụ PlantUML Salt) là đầu ra tùy chọn, giữ ID và thứ
tự, trình bày sau cây. Không cài renderer chỉ để giao spec văn bản; wireframe không chứng minh tương tác.

## Đối chiếu

So theo ID vùng: hiện diện, cha–con, thứ tự, CTA, responsive, theme và state liên quan, trên đúng revision. Ghi
khớp, lệch có chủ ý, lệch cần sửa hoặc chưa đủ bằng chứng. Invariant báo theo số đo hoặc assertion thật
(`PASS`/`FAIL`/chưa đo) và không thay cho đối chiếu `Hierarchy`; mục tiêu 100% và 200% báo riêng. Audit thiếu
spec ghi cây quan sát cùng nguồn, không gọi đó là bố cục đã duyệt và không đòi spec hồi tố.
