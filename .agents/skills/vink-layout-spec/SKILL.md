---
name: vink-layout-spec
description: Mô tả bố cục Vink bằng cây vùng, thứ tự đọc, responsive, theme và trạng thái trước khi viết UI. Dùng khi chỉ cần đặc tả hoặc phác thảo layout, hay khi skill khác cần quy ước chung; không chọn hướng thiết kế thay vink-ui-design.
---

# Vink Layout Spec

Sở hữu **cách mô tả và đối chiếu bố cục**. Hướng thiết kế, quy tắc nghiệp vụ, mã renderer và quyền thực hiện
thuộc nơi khác. Skill này không gọi ngược lại skill đã dẫn tới nó: viết xong spec thì tiếp tục việc đang làm.

## Chọn mức mô tả

| Phạm vi | Đầu ra trước khi sinh UI | Mở thêm |
| --- | --- | --- |
| Sửa nhỏ: khoảng cách, câu chữ, tiêu đề, focus | Một đoạn cho vùng bị tác động: trước → sau, màn hẹp/tăng chữ, theme/focus/state liên quan, cách kiểm. Một câu là đủ khi nó chứa các ý đó | Không |
| Chỉ phác thảo hoặc chờ chọn | Đủ số phương án được yêu cầu, rồi dừng | [Các hướng để so sánh](references/layout-spec.md#các-hướng-để-so-sánh) |
| Màn mới, redesign đáng kể, chưa chọn hướng | 2–3 hướng khác nhau về cấu trúc, khuyến nghị một hướng, đặc tả hướng đó khi đã được giao thực hiện | [Mẫu đầy đủ](references/layout-spec.md); [ví dụ](references/examples.md) khi cần thấy mức chi tiết |
| Hướng hoặc reference đã chốt | Đặc tả đúng hướng đó, kế thừa phần còn hiệu lực, không mở lại cuộc chọn | Phần mẫu còn thiếu |
| Audit | Đối chiếu spec nếu có. Thiếu thì ghi cây quan sát được và giới hạn; không gọi đó là thiết kế đã duyệt | [Đối chiếu](references/layout-spec.md#đối-chiếu) |

## Quy tắc trình bày

1. **Xuất mô tả để người dùng đọc được trước lần đầu tạo hoặc sửa mã UI, script sinh UI hay gọi công cụ
   preview.** Áp dụng cho CSS, HTML, JS/TS, `.mjs`, component Rust/Leptos, Compose và công cụ sinh ảnh UI.
   Progress message hoặc tài liệu liên kết đều được; không viết code trước rồi bổ sung ở cuối. Đọc source, mở
   ảnh và quan sát app hiện có vẫn làm trước.
2. **Đây không phải bước xin duyệt.** Đã được giao triển khai thì nêu hướng chọn và tiếp tục. Chỉ chờ khi
   người dùng yêu cầu. Quyết định chưa rõ mà đổi nghiệp vụ hoặc quyền thì làm xong phần độc lập rồi hỏi đúng
   phần thiếu.
3. **So các hướng trên cùng mặt bằng:** cùng vai trò, nội dung mẫu, viewport và một trạng thái khó chung. Chỉ
   đổi màu, font hay radius không thành hướng mới.
4. **Giữ một cây chính** có ID vùng ổn định. Grid Areas và wireframe suy ra từ cây.
5. **Đổi cấu trúc, CTA hoặc thứ tự đọc khi triển khai** thì trình bày phần spec đổi và lý do trước khi sửa
   tiếp.
6. **Đối chiếu kết quả** theo cùng vùng, state, viewport và theme. Tách concept, source đã viết, render đã mở
   và tương tác đã thử.

Kiểm component và token trong source hiện hành trước khi nói chúng tồn tại; phần chưa có ghi là đề xuất. Vùng
có cử chỉ, motion, focus, IME hay overlay cần trường `Interaction`. Tác vụ có mốc tham chiếu hoặc điều phải
đo cần `References` và `Invariants`; thiếu mốc được duyệt thì ghi đúng như vậy, không tự nâng screenshot hay
concept thành chuẩn.

Khi vùng có icon, ghi vai trò và biến thể theo [đặc tả biểu tượng](../../../docs/design-system/README.md#biểu-tượng).
Nút thường giữ nét viền. Với thanh dưới và rail, mô tả cả mục mất chọn và mục mới được chọn
trong `Interaction`. Phân biệt nền nút với nét biểu tượng.

## Hoàn tất

Mức chi tiết vừa với phạm vi, phần thu gọn trên màn hẹp có đường mở, trạng thái và hành động giữ nguyên nghĩa.
Unicode, đoạn, khổ thơ và chữ chưa lưu được giữ. Lưu nháp không phải gửi AI, duyệt hay đăng; được duyệt không
phải công khai hay tuyển chọn. Dữ liệu mẫu có nhãn. Chỉ được giao spec thì giao spec là xong; không dựng code
hay render để tăng mức bằng chứng.
