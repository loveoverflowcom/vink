---
name: vink-ui-fix
description: Sửa lỗi UI Vink đã khoanh vùng trên Web hoặc CMP, gồm bố cục, focus, nhập liệu và trình bày trạng thái. Dùng cả khi cần bàn giao bản sửa từ ảnh, finding hoặc thiết kế đã chọn.
---

# Vink UI Fix

Giải quyết một lỗi có giới hạn hoặc các biểu hiện đã có bằng chứng cùng nguyên
nhân. Với redesign toàn màn chưa có hướng chọn, dùng
[Vink UI Design](../vink-ui-design/SKILL.md). Với report-only, dùng
[Vink UI Inspector](../vink-ui-inspector/SKILL.md).

Với lỗi cục bộ đã tái hiện, dùng ngay vùng, mốc trước sửa và thao tác đã có.
Tra [hệ thiết kế](../vink-ui-design/references/design-system.md) khi cần xác nhận
token hoặc kiểu chữ, [hợp đồng tương tác](../vink-ui-design/references/interaction-ux.md)
khi sửa focus, gesture hoặc IME. Khi soạn bàn giao, dùng
[repair và bàn giao](references/repair-and-handoff.md).

Khi sửa Compose/Kotlin hoặc diagnostic host Android/iOS, dùng thêm
[Vink CMP mobile](../vink-cmp-mobile/SKILL.md) để tìm owner và chọn bằng chứng từng
target; web dùng [Vink Leptos web](../vink-leptos-web/SKILL.md).

## 1. Chốt bug contract từ dữ liệu đã có

Ghi actual/expected, screen/region/state, ảnh hoặc finding ID, source/build nếu
biết, ảnh hưởng người dùng, phạm vi đã giao và cách tái hiện. Suy ra đường dẫn từ
repo; không đòi user biết filename. Phân biệt symptom quan sát với root cause chưa
xác minh. Nếu lỗi chỉ xuất hiện sau điều hướng hoặc có thể đến từ API, giữ cùng
actor và revision, đối chiếu response, state và DOM sau thao tác. Khi chưa xác
định được điểm sai đầu tiên, theo [vink-debug](../vink-debug/SKILL.md).

Chọn kết quả đúng yêu cầu:

- **Sửa trực tiếp:** khi user đã giao sửa và có nguồn/công cụ phù hợp, thực hiện
  patch thực trong repo đúng, giữ thay đổi có sẵn của user.
- **Bàn giao/spec/prompt:** khi user yêu cầu bàn giao hoặc công cụ/quyền không hỗ
  trợ patch, trả hướng sửa cụ thể, owner đã biết, acceptance và kiểm tra cần chạy.
  Nói rõ chưa sửa code; không chỉ trả một lời hứa làm sau.

## 2. Xác định owner và nghĩa trạng thái

Đọc current source theo [bản đồ nguồn](../vink-ui-design/references/source-map.md):
caller/component, CSS/token, copy, presentation mapping, save state/API. Giữ
`--vk-*` ở owner CSS và `EditorSession`/state authority hiện có khi liên quan.
Ảnh không chứng minh component code; owner map đóng gói là điểm bắt đầu tìm.

Nếu dữ liệu đã sai ở nguồn, chuyển ca tái hiện sang
[vink-logic-fix](../vink-logic-fix/SKILL.md) khi phạm vi cho phép sửa nguồn đó.
Với yêu cầu chỉ sửa UI, nêu điểm sai đã thấy và tiếp tục phần UI độc lập. Những thay
đổi quyền, privacy, publication, durability hoặc schema cần đúng owner và bằng
chứng; một task UI không tự chốt chúng (nếu gặp quy tắc sản phẩm chưa rõ, dùng
[vink-shape](../vink-shape/SKILL.md); nếu cần đối soát đặc tả, dùng
[vink-specify](../vink-specify/SKILL.md); sửa layout/copy rõ nghĩa không cần qua shaping).

## 3. Sửa ở ranh giới nhỏ nhất

Trước patch UI/script sinh UI/preview, trình bày [LayoutSpec rút gọn](../vink-layout-spec/SKILL.md).
Với một lỗi cục bộ, một câu có thể mô tả đủ vùng, trước/sau, điều kiện và phép kiểm.
Ví dụ, ở thẻ tác phẩm, nhan đề đang đẩy trang rộng ra ở 320 px. Cho chữ xuống
dòng, rồi đo lại chiều rộng và mở cùng liên kết bằng bàn phím. Nếu đã có spec
được chọn, kế thừa spec đó và tiếp tục sửa trong phạm vi được giao.

Giữ component hiện có, semantic tokens, chữ tiếng Việt, states và accessibility.
Không thêm renderer/native stack, dependency hoặc rewrite toàn màn để sửa một
spacing hay focus (ví dụ: sửa focus SearchField không kéo theo redesign thanh điều hướng).
Không dùng animation hay spinner để che đậy tìm kiếm giật lag (phải tìm root cause: debounce, I/O, render nặng).
Khi sửa sheet/dialog: kiểm tra contract hủy, nested scroll, dismiss outside và host insets;
nếu dialog đóng do điều hướng (navigate) thì không trả focus về trang cũ đã rời đi.
Không biến “gọn hơn” thành giấu blocker, lỗi hoặc chưa lưu trong tooltip.
Khi sửa focus trên giấy, đối chiếu [delta Editor R4](../../../docs/domains/writing/editor-layout.md#focus-trên-mặt-viết-526):
kiểm vạch cục bộ bằng chuột và Tab, viền lỗi và forced-colors, rồi đối chiếu với control ngoài mặt viết.
Giữ dữ liệu nhập khi lỗi/xung đột, focus/selection và IME composition tiếng Việt.

Với phương án user đã chọn, chuyển đúng layout/hành vi/states sang owner Vink;
không tự chuyển concept thành tính năng backend đã tồn tại. Với shared token,
xác định consumer bị ảnh hưởng và các theme cần xem lại.

## 4. Kiểm tra theo rủi ro thực

Chọn dấu hiệu có thể quan sát trước và sau sửa. Với overflow, đo cạnh phần tử
bị cắt và khung chứa ở cùng viewport. Với lỗi hydration, so HTML ban đầu với
DOM và thao tác đầu tiên sau hydrate. Với IME, ghi giá trị, selection và thời
điểm commit chuỗi tổ hợp. Chạy lại đúng chuỗi thao tác trên target có lỗi.
Ghi riêng kết quả sự kiện composition mô phỏng và lần thử bằng bộ gõ hệ điều hành.

Chọn check rẻ nhất có ý nghĩa. Layout/copy thuần cần source/render review tương
ứng; không thêm unit test chỉ để lặp một CSS literal. State mapping, keyboard,
stale save acknowledgment hoặc conflict có thể cần test hành vi tập trung.

Với render thật, giữ fixture, state, viewport, theme, locale, text scale và input
sequence giữa before/after; mở ảnh mới. Không dùng mockup tạo sinh thay screenshot
để báo fix đã đạt. Nếu không có baseline, nêu đó là kiểm sau sửa, không gọi so sánh
before/after. Giữ reference/comparison policy đã chọn cho các lần recheck.
Đối chiếu đúng vùng/CTA/thứ tự đọc với spec; nêu lệch có chủ ý và gap chưa kiểm.

Khi sửa theo findings của một review, làm theo
[vòng có ngân sách](references/repair-and-handoff.md#vòng-sửa-có-điểm-dừng): chốt tiêu chí của
lượt, sửa nhóm lỗi ưu tiên, chạy lại đúng scenario và đối chiếu từng finding. Dừng theo ngân
sách hoặc khi kết quả dao động; hết ngân sách không thành PASS và không đổi baseline/mốc để
kết quả đạt.

Lệnh lấy từ `docs/engineering/README.md` hiện hành. Không bịa command hoặc áp gate
Cantos; tài liệu chỉ cần metadata/link/diff hoặc repository checks trong
`cargo xtask verify quick`, không cần chạy app. Ghi riêng PASS, FAIL, NOT_RUN, UNSUPPORTED theo
[verification guide](../vink-engineering/references/verification.md); giữ nguyên
FAIL của runner, ghi blocker bằng lời thay vì đổi test đã fail thành “chưa kiểm”.

## 5. Trả kết quả hoặc bàn giao

Nêu lỗi, điều sửa, chủ nguồn, lý do và bằng chứng đã có; tách phần còn thiếu như
mobile IME, screen reader hoặc runtime. Kết quả ghi theo
[năm chiều](../vink-ui-design/references/ux-quality.md#4-bảng-kết-quả-theo-chiều), mỗi chiều
có scenario/target. Với lỗi cục bộ, ghi target một lần, gộp các chiều dùng chung
bằng chứng vào một dòng và nêu phần chưa kiểm. Tự kiểm bản sửa của mình là `self-review`.
Handoff phải tự đủ ngữ cảnh, có acceptance
và cách xử lý blocker. Khi user muốn SudoLang, dùng
[mẫu Vink](../vink-prompt/references/prompt-template.md). Không tự post issue/comment, push, merge, deploy hay publish
khi mới có yêu cầu spec/local edit. Giữ ủy quyền đã có, không hỏi lại một cách máy móc.

## References

- [Repair và handoff](references/repair-and-handoff.md): bug contract, source owners,
  verification lanes và dữ liệu UI cần thêm khi dùng `VINK_PROMPT_INPUT_V1`.
- [Component audit](../vink-ui-inspector/references/component-audit.md): giữ finding
  ID, vùng so sánh, severity/confidence và scenario khi nhận báo cáo review.
