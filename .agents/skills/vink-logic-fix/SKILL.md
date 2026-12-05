---
name: vink-logic-fix
description: Sửa lỗi đã khoanh vùng ở quy tắc nghiệp vụ, hợp đồng API, giao dịch PostgreSQL hoặc worker của Vink. Dùng khi có kết quả sai để đối chiếu trước và sau bản sửa.
---

# Sửa lỗi logic và runtime Vink

Bắt đầu từ caller gặp lỗi, ca thất bại và hợp đồng hiện hành. Nếu chưa biết dữ liệu sai từ đâu, dùng [vink-debug](../vink-debug/SKILL.md) để lấy ca tái hiện và khoanh vùng. Với đầu vào đã có, giữ nguyên fixture, actor và phiên bản cho lần kiểm sau sửa. [Bản đồ triển khai và ranh giới phụ thuộc](../vink-engineering/SKILL.md)

| Dấu hiệu tại caller | Phép thử để chọn đúng nơi sửa |
| --- | --- |
| Giá trị đọc hoặc chuyển trạng thái sai | Chạy quy tắc thuần với đúng dữ kiện đã lưu, thêm tác nhân và sự kiện nếu quy tắc cần. Nếu kết quả sai ở một giá trị biên, kiểm cả điểm biên và hai phía. Nếu quy tắc đúng, đối chiếu các giá trị adapter thực sự truyền vào. |
| API trả sai trạng thái, hoặc Web và Admin hiểu khác nhau | So kết quả use case với response đã serialize và kết quả giải mã của consumer. Giữ fixture thể hiện lỗi, sửa tại phép chuyển đổi đầu tiên làm mất nghĩa. [Hợp đồng API](../vink-engineering/references/api-contracts.md) |
| Cùng thao tác nhưng retry, tranh chấp hoặc kết quả đến muộn làm đổi dữ liệu | Ghi hai lượt đọc/ghi, revision hoặc lease ở lúc nhận việc và lúc commit. Điều khiển thứ tự gây lỗi. Với cam kết bền vững, dùng hai giao dịch trên PostgreSQL thật khi cần và đọc lại sau commit qua caller. [Chuyển trạng thái và race](../vink-behavior/SKILL.md) |

Ví dụ, nếu Reader vẫn hiện bài sau khi xóa, dùng cùng bài và quyền đọc để đối chiếu kết quả xóa, lần đọc công khai mới và nội dung Reader sau điều hướng. Nếu lần đọc mới còn trả bài, lần ngược về truy vấn đọc và trạng thái xuất bản đã commit. Nếu lần đọc mới đã từ chối nhưng Reader vẫn hiện nội dung, thử trả phản hồi cũ sau phản hồi mới để kiểm owner của state phía Web. Chỉ điều tra cache hoặc worker khi trace cho thấy luồng này dùng chúng. [Vòng đời xuất bản](../vink-publication/SKILL.md)

Chọn assertion từ hành vi caller hoặc trạng thái bền vững mà hợp đồng yêu cầu. Chạy thấy RED ở mã cũ, sửa tại owner rồi chạy lại đúng assertion cùng ca đối chứng. Giữ nguyên các kiểm tra bảo vệ quyền và dữ liệu khi sửa. Nếu có migration, retry hay nhiều writer, kiểm điều kiện có thể ghi một phần hoặc hai lần tại đúng ranh giới đó. Ghi lệnh, SHA, kết quả và phần chưa kiểm theo [hướng dẫn kiểm chứng](../vink-engineering/references/verification.md). Khi chỉ có test thuần hoặc fake store, giới hạn kết luận ở quy tắc hoặc adapter đã chạy.
