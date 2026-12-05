---
name: vink-debug
description: Điều tra lỗi Vink chưa rõ nguyên nhân, lỗi tái phát, lúc được lúc mất hoặc đi qua nhiều thành phần. Dùng khi cần tái hiện, phân biệt các giả thuyết và tìm đúng nơi sửa.
---

# Điều tra lỗi Vink

**Bắt đầu từ thao tác gây lỗi.** Ghi đầu vào, trạng thái ban đầu, kết quả thực tế và kết quả mong đợi. Dẫn tới yêu cầu đang có hiệu lực hoặc hợp đồng của caller trong [bản đồ miền](../../../docs/domains/README.md). Nếu cách hiểu đúng còn phụ thuộc một quyết định sản phẩm đang mở, ghi câu hỏi đó theo [vink-shape](../vink-shape/SKILL.md) và tiếp tục những phép đo độc lập.

**Chọn độ sâu.** Khi lỗi ổn định, đã biết thành phần chịu trách nhiệm và một phép kiểm đủ phân biệt trước/sau, ghi nhận lần lỗi rồi đi thẳng đến bản sửa. Với lỗi tái phát, không ổn định hoặc đi qua nhiều thành phần, giữ cùng một ca tái hiện trong suốt quá trình sau.

1. **Giữ mốc trước sửa.** Ghi SHA và thay đổi cục bộ liên quan, lệnh hoặc chuỗi thao tác, phiên bản/target và dấu hiệu sai cụ thể. Tận dụng test đang có. Nếu cần, thêm một ca hồi quy hoặc một phép đo trên trình duyệt. RED có giá trị khi phép kiểm chạy đến chỗ quan sát và sai đúng như báo cáo. Lỗi khởi động hay bộ lọc chọn 0 test cần được xử lý riêng.
2. **Tìm ranh giới đầu tiên cho kết quả sai.** Lần từ caller qua các thành phần thực sự tham gia. Đặt một ca đúng cạnh ca lỗi, đối chiếu đầu vào và đầu ra ở cùng bước. Với lỗi ngắt quãng, ghi thứ tự sự kiện, phiên bản hoặc seed và số lần gặp trên tổng số lần chạy. Thu nhỏ đầu vào hay chuỗi thao tác khi vẫn giữ được dấu hiệu sai.
3. **Thử một giả thuyết.** Nêu cơ chế nghi ngờ, kết quả dự đoán và quan sát nào có thể bác bỏ nó. Đổi một điều kiện mỗi lần. Nếu hai lần thử liên tiếp vẫn chưa phân biệt được các nguyên nhân, hoặc sửa ở A làm lỗi xuất hiện ở B, dừng vá, ghi giả thuyết đã loại và chọn phép đo phân biệt tiếp theo. Khi phải phân lại trách nhiệm giữa các thành phần, đưa bằng chứng sang [vink-architect](../vink-architect/SKILL.md).
4. **Sửa và kiểm lại trong phạm vi được giao.** Khi giải thích được điểm sai và cách nó lan đến caller, sửa ngay tại đó. Dùng [vink-ui-fix](../vink-ui-fix/SKILL.md) cho renderer, tương tác hoặc bố cục, [vink-logic-fix](../vink-logic-fix/SKILL.md) cho quy tắc, API, dữ liệu hoặc worker. Mang theo ca RED và lệnh đã chạy. Nếu yêu cầu chỉ là điều tra, trả điểm sai và bằng chứng.
5. **Chạy lại đúng phép kiểm trên bản sửa cuối.** Giữ nguyên đầu vào và tiêu chí, kiểm thêm ca đúng lân cận có thể bị ảnh hưởng. Ép tải lại trang, chèn thời gian chờ hay nới assertion có thể làm mất dấu hiệu sai dù nguyên nhân vẫn còn. Với lỗi chập chờn, kiểm soát thứ tự hoặc ghi tần suất trước và sau. Nếu chưa tái hiện được, ghi các điều kiện đã thử, phần đã xác minh riêng và phép đo tiếp theo. [Hướng dẫn kiểm chứng](../vink-engineering/references/verification.md)

## Mẫu bàn giao

| Phần | Nội dung để người nhận chạy lại |
| --- | --- |
| Điều tra | Thao tác và nguồn kỳ vọng · SHA/điều kiện · kết quả sai · phép thử phân biệt · nguyên nhân đã xác minh hoặc giả thuyết còn mở |
| Bản sửa và bằng chứng | Thành phần đã sửa · lệnh hoặc thao tác · RED trước sửa → kết quả trên bản sửa cuối · ca đối chứng · ranh giới đã kiểm và phần còn thiếu |

Với lỗi nhỏ, hai dòng là đủ. Ghi kết quả runner nguyên trạng, kèm lý do khi thiếu môi trường. Khi có review độc lập, đưa người review ca RED để họ thử bác bỏ kết luận từ caller.
