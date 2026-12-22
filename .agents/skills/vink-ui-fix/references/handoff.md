# Bàn giao bản sửa UI

Dùng khi được yêu cầu bàn giao hoặc không thể patch. Nói rõ **chưa sửa code**; trả hướng sửa cụ thể, không hứa làm sau. Điền
[mẫu VINK_PROMPT_INPUT_V1](../../vink-prompt/references/prompt-template.md); người dùng muốn SudoLang thì vẫn dùng các trường của mẫu
này. Giữ quyền thực thi đã được giao.

Một chỉnh sửa nhỏ chỉ cần vùng/trạng thái, chữ hoặc bố cục trước và sau, owner và phép kiểm trong các trường ngắn. Bàn giao từ audit
hoặc thiết kế thì thêm:

- **`FINDINGS`:** ID, scenario/target, quan sát, bằng chứng đã mở, giả thuyết cần kiểm. `unknown` vẫn là `unknown`; giả thuyết trong
  báo cáo nhận vào vẫn là giả thuyết cho tới khi trace source hoặc tái hiện.
- **`LAYOUT_SPEC`:** hướng đã chọn, revision, hành vi responsive, theme, focus và trạng thái lỗi liên quan. Không bắt chọn lại hướng.
- **`UX_CRITERIA`:** mốc thị giác kèm revision và trạng thái duyệt, invariant quyết định. Giữ `REFERENCES` nếu prompt nguồn đã dùng
  trường đó.
- **`VERIFY`:** render đúng màn và state, kiểm thao tác riêng khi AC đòi hỏi, đối chiếu cùng kịch bản nếu có ảnh trước khi sửa. Bàn
  giao một lượt audit thì ghi [năm chiều](../../vink-ui-design/references/ux-quality.md#4-bảng-kết-quả-theo-chiều) và phần còn thiếu.
- **Blocker:** prerequisite, lệnh tiếp tục và phần độc lập đã làm được.

Tên file, component hay lệnh chỉ ghi khi đã đọc ở checkout hiện hành.
