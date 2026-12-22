---
name: vink-shape
description: Làm rõ quy tắc sản phẩm Vink chưa có quyết định, tách phần thuộc chủ sản phẩm khỏi lựa chọn kỹ thuật và hỏi đúng điểm cần chốt. Dùng cho ý tưởng mới hoặc thay đổi quyền, trạng thái, nghĩa dữ liệu; quy tắc đã chốt dùng vink-specify.
---

# Vink shape

Bắt đầu từ một tình huống sử dụng cụ thể: **Ai đang làm gì, với đối tượng nào, mong đợi kết quả gì,
và điều gì xảy ra khi thao tác không thành công?**

Bản sửa lỗi giao diện rõ nghĩa, refactor kỹ thuật và lát cắt đã đủ quyết định không cần bước này;
làm thẳng bằng skill chính của việc đó.

## 1. Tìm phần đã chốt trước khi hỏi

1. Chạy `cargo xtask decision query <ID>`, hoặc `--domain <miền>` khi chưa biết ID, và đọc nội dung
   [revision hiện hành](../../../docs/decisions/README.md#tra-cứu-theo-phạm-vi-công-việc). Áp dụng phần đã chốt, kể cả khi ID còn `OPEN` một phần. Chỉ dùng revision
   lịch sử để giải thích bối cảnh.
2. Đọc đúng mục của miền trong [câu hỏi theo miền](references/domain-lenses.md) rồi theo link tới yêu
   cầu. Miền chưa có mục riêng thì mở từ [bản đồ miền](../../../docs/domains/README.md). Đối chiếu với
   code hiện hành.
3. Với câu hỏi “đã triển khai chưa”, tra
   [registry triển khai và bằng chứng](../../../docs/decisions/product-decision-coverage.md) và mã của
   nền tảng đang xét.

Quét sáu nhóm, chỉ đào sâu nhóm tác động đến phần đang làm:

- **Mục tiêu và phạm vi:** bản đầu làm tới đâu, hoãn (`DEFERRED`) điều gì?
- **Quyền:** ai được làm, trên nội dung của ai, trong điều kiện nào, ai được đổi quyết định trước đó?
- **Vòng đời:** sửa, gửi, duyệt, công khai, chuyển riêng tư, xóa và khôi phục quan hệ thế nào?
- **Trải nghiệm:** người dùng thấy gì, làm gì tiếp, xử lý chờ/lỗi/xung đột/mất kết nối ra sao?
- **Dữ liệu:** thu thập gì, vì mục đích gì, ai được đọc, có gửi ra ngoài (như AI provider) không, lưu và
  xóa thế nào?
- **Vận hành:** ai xử lý phần AI không quyết định được, có thực sự gửi thông báo, có hàng đợi và cam kết
  phản hồi không?

## 2. Phân biệt quyết định sản phẩm với lựa chọn kỹ thuật

| Loại vấn đề | Cách xử lý |
| --- | --- |
| Đã có quyết định rõ, còn hiệu lực (`PRODUCT_CONFIRMED`, ADR) | Áp dụng và dẫn nguồn chính xác |
| Lựa chọn kỹ thuật thông thường trong phạm vi đã giao | Agent tự quyết dựa trên code, ranh giới kiến trúc và bằng chứng |
| Chi tiết có thể đảo ngược, không đổi quyền hoặc hành vi chính | Chọn theo chuẩn hiện có, ghi giả định (`assumptions`) kèm điều kiện xem lại |
| Lựa chọn làm đổi quyền, phạm vi công khai, nghĩa dữ liệu hoặc hành vi chính | Hỏi chủ sản phẩm nếu chưa có quyết định (`open_product`) |
| Điểm mở thuộc tính năng chưa làm tới | Ghi lại cùng điều kiện cần xem xét, tiếp tục phần độc lập hiện tại |
| Hai nguồn quyết định hoặc code và PRD mâu thuẫn | Đối chiếu nguồn, thời điểm và phạm vi thay thế; chỉ hỏi phần mâu thuẫn còn lại |

- **Dữ liệu:** thêm bảng PostgreSQL hay chọn index là lựa chọn kỹ thuật. Bảng đó lưu toàn văn nháp riêng,
  ai được đọc và có gửi sang provider AI hay không là quyết định sản phẩm.
- **Tương tác:** đường cong animation, thời lượng transition và thứ tự focus là lựa chọn kỹ thuật. Cử chỉ
  phá hủy (vuốt để xóa bài, bỏ bản nháp) hoặc đổi điều hướng (vuốt toàn màn để đổi tab) là `open_product`.
- **Baseline trong code:** hành vi pure core cho một mục còn `OPEN`, như `O-04` về bình luận chờ duyệt khi
  xóa bài, **không** có nghĩa chủ sản phẩm đã chốt. Khi làm tính năng phụ thuộc trực tiếp, nêu rõ và hỏi.

Giữ các quyết định nền tảng trừ khi chủ sản phẩm yêu cầu xem lại: hai mức riêng tư (“Chỉ mình tôi” /
“Công khai”), quản trị viên đứng trên kết quả của trợ lý AI (`MOD-09`), nháp riêng không gửi sang AI chỉ
vì vừa lưu (`MOD-05`, `INV-08`), và nhóm tuổi / nhiều chương (`WR-04`) / Tạp Chí đang `DEFERRED`. Không lấy
tính năng đang hoãn làm use case để biện hộ cho phạm vi hay dependency mới.

## 3. Cách hỏi: một tình huống, hai phương án, một đề xuất

Hỏi **1–3 câu mỗi lượt**, câu có tác động lớn nhất trước, bằng công cụ hỏi trắc nghiệm của môi trường nếu
phù hợp. Mỗi câu nêu một tình huống cụ thể của Vink, hai phương án kèm hệ quả dễ thấy với người đọc, tác
giả hoặc quản trị viên, và một khuyến nghị có lý do gắn với nguyên tắc hiện có. Ví dụ:

> **Tình huống:** Một bình luận đã có 20 lượt “Ưng”. Sau đó người viết sửa nội dung và bản sửa được duyệt.
> - **Phương án A:** Giữ nguyên 20 lượt (hợp với sửa chính tả, nhưng nếu đổi hẳn ý thì 20 lượt cũ tạo cảm
>   giác cộng đồng đồng tình với nội dung mới).
> - **Phương án B (Khuyến nghị):** Gắn “Ưng” với đúng phiên bản đã được ghi nhận; số đếm công khai bắt đầu
>   lại cho bản sửa, dữ liệu cũ vẫn giữ để đối chiếu (đề xuất cho `O-06` theo `LVE-FR-04`).

## 4. Đầu ra và điểm dừng

Dừng khi mọi điểm ảnh hưởng đến task đã có quyết định, giả định đảo ngược được hoặc câu hỏi đã gửi. Trả bản
tóm tắt theo các trường `DECISIONS` của [VINK_PROMPT_INPUT_V1](../vink-prompt/references/prompt-template.md):

- **Phạm vi và tình huống chính:** làm gì ở lượt này, hoãn gì.
- **`confirmed`:** quy tắc đã chốt và nguồn dẫn.
- **`open_product`:** câu hỏi của chủ sản phẩm (`decision_owner: product`, `affected_requirements`, `blocks`).
- **`open_technical` và `assumptions`:** lựa chọn kỹ thuật agent xử lý và giả định có thể đảo ngược.

Khi chủ sản phẩm đã trả lời, ghi kết quả qua [vink-specify](../vink-specify/SKILL.md). Nếu task còn thiết kế,
triển khai hoặc viết prompt, quay về skill chính của task và làm tiếp phần độc lập, không chờ xin phép thêm.
