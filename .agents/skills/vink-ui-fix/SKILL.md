---
name: vink-ui-fix
description: Sửa một lỗi UI Vink có phạm vi rõ hoặc soạn bàn giao triển khai từ ảnh, finding, issue, source hoặc phương án đã chọn. Dùng cho layout, overflow, typography, copy, icon, focus và trình bày trạng thái; tìm owner hiện có, giữ semantics sản phẩm, kiểm lại cùng kịch bản. Khi không có quyền/công cụ sửa code, cung cấp đặc tả hoặc prompt Vink có nguồn; không gọi bàn giao là bản sửa đã chạy.
---

# Vink UI Fix

Giải quyết một lỗi có giới hạn hoặc các biểu hiện đã có bằng chứng cùng nguyên
nhân. Với redesign toàn màn chưa có hướng chọn, dùng
[Vink UI Design](../vink-ui-design/SKILL.md). Với report-only, dùng
[Vink UI Inspector](../vink-ui-inspector/SKILL.md).

Đọc [repair và bàn giao](references/repair-and-handoff.md),
[ngữ cảnh Vink](../vink-ui-design/references/product-context.md),
[tiêu chí UI](../vink-ui-design/references/design-system.md),
[tiêu chuẩn interaction UX](../vink-ui-design/references/interaction-ux.md) và
[quy trình Chat](../vink-ui-design/references/chat-workflow.md) theo phần liên quan.
Đọc các reference tương ứng trong checkout hiện hành.

Khi sửa Compose/Kotlin hoặc diagnostic host Android/iOS, dùng thêm
[Vink CMP mobile](../vink-cmp-mobile/SKILL.md) để tìm owner và chọn bằng chứng từng
target; web dùng [Vink Leptos web](../vink-leptos-web/SKILL.md).

## 1. Chốt bug contract từ dữ liệu đã có

Ghi actual/expected, screen/region/state, ảnh hoặc finding ID, source/build nếu
biết, ảnh hưởng người dùng, phạm vi đã giao và cách tái hiện. Suy ra đường dẫn từ
repo; không đòi user biết filename. Phân biệt symptom quan sát với root cause chưa
xác minh. Thiếu runtime không ngăn việc đọc nguồn hoặc soạn repair spec có ích.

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

Nếu dữ liệu/domain decision sai, đừng che bằng CSS hoặc điều kiện UI. Nêu phần
nghiệp vụ cần sửa và tiếp tục phần độc lập trong phạm vi user đã giao. Những thay
đổi quyền, privacy, publication, durability hoặc schema cần đúng owner và bằng
chứng; một task UI không tự chốt chúng (nếu gặp quy tắc sản phẩm chưa rõ, dùng
[vink-shape](../vink-shape/SKILL.md); nếu cần đối soát đặc tả, dùng
[vink-specify](../vink-specify/SKILL.md); sửa layout/copy rõ nghĩa không cần qua shaping).

## 3. Sửa ở ranh giới nhỏ nhất

Trước patch UI/script sinh UI/preview, xuất
[LayoutSpec rút gọn](../vink-layout-spec/references/layout-spec.md): cây vùng bị
tác động, trước/sau, màn hẹp/theme/state liên quan và cách kiểm. Dùng
[quy trình LayoutSpec](../vink-layout-spec/SKILL.md) cho thời điểm trình bày;
sửa padding/copy không cần ba phương án toàn màn. Nếu đã có spec được chọn, kế
thừa và chỉ bổ sung phần thiếu hoặc thay đổi có lý do trước patch. Được giao sửa
thì tiếp tục, không thêm bước chờ duyệt mô tả.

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
có scenario/target; tự kiểm bản sửa của mình là `self-review`.
Handoff phải tự đủ ngữ cảnh, có acceptance
và cách xử lý blocker. Khi user muốn SudoLang, dùng
[mẫu Vink](../vink-prompt/references/prompt-template.md). Không tự post issue/comment, push, merge, deploy hay publish
khi mới có yêu cầu spec/local edit. Giữ ủy quyền đã có, không hỏi lại một cách máy móc.

## References

- [Repair và handoff](references/repair-and-handoff.md): bug contract, source owners,
  verification lanes và dữ liệu UI cần thêm khi dùng `VINK_PROMPT_INPUT_V1`.
- [Component audit](../vink-ui-inspector/references/component-audit.md): giữ finding
  ID, vùng so sánh, severity/confidence và scenario khi nhận báo cáo review.
