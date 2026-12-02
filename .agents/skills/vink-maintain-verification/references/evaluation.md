# Đo chi phí, sức bắt lỗi và hiệu quả hướng dẫn

## Chọn phép kiểm và phép đo

- Chốt lỗi nào phải bị phát hiện, kết quả nào cần giữ và kiểm chứng qua đầu vào/đầu ra nào.
  Chẳng hạn kiểm đầu ra công khai thiếu văn bản riêng, lần lưu stale không ghi, hoặc registry
  phân biệt proposal mới nhất với revision có hiệu lực. Một ca đối chứng lỗi phải đi đến đúng
  assertion và thất bại vì hành vi đã gieo. Lỗi biên dịch ngoài chủ đích, timeout, nhiễu và
  đột biến tương đương cần ghi riêng. Đối chiếu với ca nguyên bản để phát hiện false fail.
- Ưu tiên lệnh hoặc fixture hiện có. Dùng property test hay mô hình hữu hạn khi cần bao phủ
  thêm trạng thái. Dùng PostgreSQL hoặc trình duyệt thật khi kết luận phụ thuộc transaction,
  khóa, hydration hoặc tương tác. Dữ liệu giả và mock chỉ chứng minh hành vi thuộc ranh giới
  mà chúng thực sự đi qua. [Testing Overview](https://abseil.io/resources/swe-book/html/ch11.html)
  và [Unit Testing](https://abseil.io/resources/swe-book/html/ch12.html) giải thích cách chọn
  phạm vi, tài nguyên và assertion quan sát được.
- Khi cân nhắc chi phí, ghi số được chọn và thực chạy, tách cold/warm và nêu phần thời gian
  bao gồm bootstrap, build, fixture hay test. Với peak RSS, ghi công cụ, đối tượng đo và chu
  kỳ lấy mẫu. Với flake, ghi số lỗi trên tổng lượt cùng đầu vào và cách tính rerun. Với sức
  bắt lỗi, ghi số lỗi đã phát hiện trên tập lỗi đã biết có thể quan sát. Báo cỡ mẫu và yếu tố
  nhiễu khi so sánh. [#497](https://github.com/loveoverflowcom/vink/issues/497) sở hữu baseline
  thời gian/RAM của các bước DevEx. Mỗi lần đo ở đây chỉ phục vụ lựa chọn đang xét.

## So sánh hướng dẫn trước và sau

1. Nêu giả thuyết có thể bị bác bỏ. Ví dụ, entry mới giúp agent phát hiện bằng chứng sai SHA
   mà ca sửa link vẫn chỉ cần static. Chọn ít ca với kỳ vọng từ AC, hợp đồng hoặc fixture đã
   ghim trước khi đọc candidate. Có thể dùng ca docs-only, tái dùng đúng phạm vi, SHA stale,
   selector rỗng, assertion bắt lỗi gieo, hoặc claim transaction chỉ có mock. Dành ca chưa
   dùng để chỉnh skill làm holdout nếu có đủ mẫu. [#180](https://github.com/loveoverflowcom/vink/issues/180)
   sở hữu corpus và campaign đánh giá skill.
2. Nếu có runtime được phép dùng, ghép từng ca giữa baseline và candidate. Giữ repo, fixture,
   model, cấu hình, quyền, budget và oracle giống nhau. Chạy trong hai context độc lập. Lane
   routing để agent tự chọn hướng dẫn, lane forced-load nạp skill có chủ đích để kiểm khả năng
   áp dụng. Ghi số lượt và kết quả từng ca theo AC, false PASS/FAIL, lần làm lại, file/skill
   thực đọc và thời gian hoặc token khi có trace. Ghi độ bất định với mẫu nhỏ. Giữ nguyên
   oracle nếu candidate trượt.
3. Với walkthrough thủ công hoặc đối chiếu source, ghi SHA, case, kết quả kỳ vọng, đường đọc
   thực tế và đầu ra lệnh quan sát được. Đếm byte/dòng của các file thực đọc bằng cùng phương
   pháp cho hai bản. Chỉ dùng số đo đó để kết luận về walkthrough. Ghi live evaluation
   `NOT_RUN` và activation `UNOBSERVABLE` khi thiếu runtime hoặc trace tương ứng.
   [Agent Skills Specification](https://agentskills.io/specification#progressive-disclosure)
   mô tả cách mở reference theo nhu cầu.

Giữ tiêu chí theo AC và lỗi đã biết, không đặt ngưỡng điểm, coverage hay mutation chung. Chỉ
cân nhắc dự án công cụ riêng khi một nhu cầu lặp lại đã có bằng chứng về lợi ích, chi phí và
khả năng tích hợp. Lưu bằng chứng theo [hướng dẫn hiện hành](../../vink-engineering/references/verification.md#evidence-handoff-and-provenance).
