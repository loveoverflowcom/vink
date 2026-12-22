---
name: vink-logic-fix
description: Sửa lỗi Vink đã biết nơi sai ở quy tắc nghiệp vụ, API, giao dịch PostgreSQL hoặc worker, khi đã có đầu vào và kết quả sai để so trước/sau. Chưa rõ nguyên nhân hoặc lúc được lúc mất thì dùng vink-debug.
---

# Sửa lỗi logic và runtime Vink

1. **Chốt ca lỗi.** Ghi đầu vào, actor, phiên bản, kết quả sai và kết quả mà hợp đồng yêu cầu. Giữ
   nguyên ca này đến lần kiểm cuối.
2. **Thấy RED ở mã cũ.** Đặt assertion ở hành vi caller hoặc trạng thái bền vững. RED phải chạy tới
   đúng chỗ quan sát và sai như báo cáo. Nếu kết quả sai nằm ở nơi khác dự đoán, lỗi chưa được khoanh
   vùng: mang ca này sang [vink-debug](../vink-debug/SKILL.md).
3. **Sửa tại owner.** Không nới kiểm tra quyền, phiên bản hay dữ liệu để qua ca lỗi.
4. **Chạy lại** đúng assertion đó và một ca đúng lân cận. Ghi lệnh, SHA, ranh giới, kết quả và phần
   chưa kiểm. Test thuần hoặc fake store chỉ kết luận cho quy tắc hoặc adapter đã chạy.

Lỗi validation một owner dừng ở bốn bước trên, với `cargo xtask verify unit <owner> --filter <tên>`.

## Chọn nơi đặt phép thử

| Dấu hiệu tại caller | Phép thử |
| --- | --- |
| Giá trị hoặc chuyển trạng thái sai | Chạy quy tắc thuần với đúng dữ kiện đã lưu. Sai ở giá trị biên thì kiểm cả điểm biên và hai phía. Quy tắc đúng thì đối chiếu giá trị adapter thực sự truyền vào |
| API trả sai, hoặc Web và Admin hiểu khác nhau | So kết quả use case, response đã serialize và kết quả giải mã của consumer. Sửa ở phép chuyển đổi đầu tiên làm mất nghĩa. Đổi wire thì theo [hợp đồng API](../vink-engineering/references/api-contracts.md) |
| Retry, tranh chấp hoặc kết quả đến muộn làm đổi dữ liệu | Điều khiển đúng thứ tự gây lỗi bằng hai giao dịch trên PostgreSQL thật, rồi đọc lại sau commit qua caller. Kiểm chỗ có thể ghi một phần hoặc hai lần. [Fence và phục hồi](../vink-engineering/references/durable-writes.md) |
| Sai revision, quyết định duyệt, con trỏ công khai hoặc trang ở URL cũ | Tách từng dữ kiện theo [vink-publication](../vink-publication/SKILL.md) trước khi chọn nơi sửa |

Ví dụ, Reader vẫn hiện bài sau khi xóa. Với cùng bài và quyền đọc, đối chiếu kết quả xóa, một lần đọc
công khai mới và Reader sau điều hướng. Lần đọc mới còn trả bài thì lần ngược về truy vấn và trạng thái
xuất bản đã commit. Lần đọc mới đã từ chối thì trả phản hồi cũ sau phản hồi mới để kiểm owner của state
phía Web. Chỉ xét cache hoặc worker khi trace cho thấy luồng này dùng chúng.
