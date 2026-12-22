# Đo chi phí, sức bắt lỗi và hiệu quả hướng dẫn

## Đo một phép kiểm

- **Sức bắt lỗi:** chốt lỗi nào phải bị phát hiện và qua đầu vào/đầu ra nào, ví dụ đầu ra công khai không chứa
  văn bản riêng hoặc lần lưu stale không ghi. Ca lỗi phải đi đến đúng assertion và thất bại vì hành vi đã gieo.
  Ghi riêng lỗi biên dịch ngoài chủ đích, timeout, nhiễu và đột biến tương đương. Báo số lỗi phát hiện trên tập
  lỗi đã biết có thể quan sát.
- **Chi phí:** ghi số được chọn và số thực chạy, tách cold/warm, nêu thời gian gồm bootstrap, build, fixture hay
  test. Với peak RSS, ghi công cụ, đối tượng đo và chu kỳ lấy mẫu.
  [#497](https://github.com/loveoverflowcom/vink/issues/497) sở hữu baseline DevEx.
- **Flake:** ghi số lỗi trên tổng lượt cùng đầu vào và cách tính rerun.

Báo cỡ mẫu và yếu tố nhiễu khi so sánh. Dùng property test hoặc mô hình hữu hạn khi chúng bao phủ thêm trạng thái.

## So sánh hướng dẫn trước và sau

1. Nêu giả thuyết có thể bị bác bỏ và chọn ít ca với kỳ vọng từ AC, hợp đồng hoặc fixture đã ghim trước khi đọc
   bản mới: docs-only, tái dùng đúng phạm vi, SHA stale, selector rỗng, lỗi gieo, hoặc claim transaction chỉ có
   mock. Để riêng ca chưa dùng khi chỉnh skill làm holdout nếu đủ mẫu.
   [#180](https://github.com/loveoverflowcom/vink/issues/180) sở hữu corpus và campaign đánh giá skill.
2. Có runtime được phép dùng thì ghép từng ca giữa hai bản, trong hai context độc lập, với repo, fixture, model,
   cấu hình, quyền, budget và oracle giống nhau. Lane routing để agent tự chọn hướng dẫn; lane forced-load nạp
   skill có chủ đích. Ghi kết quả từng ca theo AC, false PASS/FAIL, lần làm lại, file thực đọc và token nếu có
   trace. Giữ nguyên oracle nếu bản mới trượt, và ghi độ bất định khi mẫu nhỏ.
3. Đối chiếu thủ công thì ghi SHA, ca, kỳ vọng và đường đọc. Đếm byte của các file phải đọc bằng cùng phương pháp
   cho hai bản. Số đo đó chỉ kết luận về walkthrough: ghi live evaluation `NOT_RUN` và activation `UNOBSERVABLE`.

Không đặt ngưỡng điểm, coverage hay mutation chung. Chỉ cân nhắc dự án công cụ riêng khi nhu cầu lặp lại đã có
bằng chứng về lợi ích và chi phí.
