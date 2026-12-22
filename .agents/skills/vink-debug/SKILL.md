---
name: vink-debug
description: Điều tra lỗi Vink chưa rõ nguyên nhân, tái phát, lúc được lúc mất hoặc đi qua nhiều thành phần, rồi sửa tại nơi sai nếu được giao. Đã biết nơi sai thì dùng vink-logic-fix hoặc vink-ui-fix.
---

# Điều tra lỗi Vink

Giữ một ca tái hiện từ đầu đến lần kiểm cuối. Nếu ngay từ đầu lỗi đã ổn định, biết thành phần chịu trách
nhiệm và có một phép kiểm phân biệt trước/sau, ghi lần lỗi rồi chuyển thẳng tới bước 4.

1. **Giữ mốc trước sửa.** Ghi thao tác, đầu vào, trạng thái đầu, kết quả sai và kết quả mong đợi theo hợp
   đồng của caller; tra [bản đồ miền](../../../docs/domains/README.md) khi chưa rõ kết quả nào đúng. Kèm
   SHA, thay đổi cục bộ và target. Dùng test đang có, hoặc thêm một ca hồi quy hay một phép đo trên trình
   duyệt. RED có giá trị khi chạy tới chỗ quan sát và sai đúng như báo cáo; lỗi khởi động hoặc bộ lọc
   chọn 0 test là việc khác.
2. **Tìm ranh giới đầu tiên cho kết quả sai.** Lần từ caller qua các thành phần thực sự tham gia. Đặt một
   ca đúng cạnh ca lỗi và so đầu vào, đầu ra ở cùng bước. Lỗi xuyên UI và backend: với cùng actor và
   revision, đối chiếu dữ liệu đã commit, response, state phía client rồi DOM. Lỗi ngắt quãng: ghi thứ tự
   sự kiện, seed và số lần gặp trên tổng số lần chạy. Thu nhỏ ca khi vẫn giữ được dấu hiệu sai.
3. **Thử một giả thuyết mỗi lần.** Nêu cơ chế nghi ngờ, kết quả dự đoán và quan sát có thể bác bỏ nó. Hai
   lần liên tiếp chưa phân biệt được nguyên nhân, hoặc sửa ở A làm lỗi xuất hiện ở B, thì dừng vá, ghi giả
   thuyết đã loại và chọn phép đo tiếp theo.
4. **Sửa tại điểm sai nếu được giao.** Khi giải thích được điểm sai và cách nó lan đến caller, sửa ngay ở
   đó, giữ nguyên kiểm tra quyền và dữ liệu. Nếu chỉ được giao điều tra, trả điểm sai và bằng chứng.
5. **Chạy lại đúng ca đó** trên bản sửa cuối cùng một ca đúng lân cận. Tải lại trang, chèn thời gian chờ
   hay nới assertion có thể che dấu hiệu sai mà nguyên nhân vẫn còn. Lỗi chập chờn cần điều khiển thứ tự,
   hoặc tần suất trước và sau. Chưa tái hiện được thì ghi điều kiện đã thử và phép đo tiếp theo.

## Mở thêm khi điểm sai nằm ở

| Điểm sai | Mở |
| --- | --- |
| Renderer, focus, nhập liệu hoặc bố cục | [vink-ui-fix](../vink-ui-fix/SKILL.md), mang theo ca RED |
| Giao dịch, khóa, retry hoặc worker | [Durable writes](../vink-engineering/references/durable-writes.md) |
| Revision, kiểm duyệt hoặc con trỏ công khai | [vink-publication](../vink-publication/SKILL.md) |
| Trách nhiệm phải chia lại giữa các thành phần | [vink-architect](../vink-architect/SKILL.md), kèm bằng chứng |
| Hành vi đúng còn là quyết định sản phẩm mở | [vink-shape](../vink-shape/SKILL.md) cho riêng câu hỏi đó; tiếp tục phép đo độc lập |
| Chưa rõ phép kiểm nào chứng minh được kết luận | [Chọn bằng chứng](../vink-engineering/references/verification.md#select-evidence-by-the-claim) |

## Bàn giao

Lỗi nhỏ chỉ cần hai dòng. Ghi kết quả runner nguyên trạng, kèm lý do khi thiếu môi trường.

- **Điều tra:** thao tác và nguồn kỳ vọng · SHA/điều kiện · kết quả sai · phép thử phân biệt · nguyên nhân
  đã xác minh hoặc giả thuyết còn mở.
- **Bản sửa:** thành phần đã sửa · lệnh · RED → kết quả trên bản sửa cuối · ca đối chứng · ranh giới đã
  kiểm và phần còn thiếu. Có review độc lập thì đưa kèm ca RED để họ thử bác bỏ kết luận.
