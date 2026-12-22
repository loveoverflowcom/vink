---
name: vink-maintain-verification
description: Sửa bản đồ tính năng, lane, selector, fixture hoặc hướng dẫn kiểm chứng của Vink khi chúng lệch với code, bỏ sót lỗi hoặc tốn công lặp lại. Chạy kiểm cho một thay đổi thì dùng skill của thay đổi đó.
---

# Bảo trì kiểm chứng Vink

Việc này sửa **cách kiểm**. Kết quả là một owner đã đúng trở lại, kèm bằng chứng nó bắt được lỗi cần bắt.

## 1. Tìm chỗ lệch

Ghim SHA, thay đổi cục bộ, selector, fixture và target. Lần từ điểm vào qua caller, dữ liệu/quyền và trạng thái
quan sát được đến assertion hiện có. Tách SSR công khai, API riêng tư và tương tác sau hydrate khi chúng ảnh
hưởng đến kết luận. Rồi phân loại và sửa ở đúng owner:

| Chỗ lệch | Owner để sửa |
| --- | --- |
| Hành trình, precondition, coverage mô tả sai | [Feature map](../../../docs/engineering/feature-map.md) |
| Lệnh, selector, scenario | Code trong [xtask](../../../xtask/src/main.rs), rồi [scoped workflows](../../../docs/engineering/scoped-workflows.md) khi hợp đồng lệnh đổi |
| Planner chọn thiếu hoặc thừa | [Registry planner](../../../xtask/src/changed/rules.rs) và fixture test của nó; kiểm lại plan với selector tường minh |
| Setup, giới hạn của lane | [Development](../../../docs/engineering/README.md#lane-chứng-minh-gì) |
| Môi trường không hỗ trợ, giới hạn host | [Local resource budget](../../../docs/engineering/local-resource-budget.md) |
| Fixture đổi chỗ, route hoặc asset bị xóa | Giữ assertion ở đúng [ranh giới Web/Preview/Test](../../../docs/engineering/web-preview-boundary.md) |
| Kết quả mong đợi sai | [Nguồn đặc tả](../../../docs/references/specification-ownership.md) |
| Thiếu assertion | Test tại owner của hành vi |
| Sản phẩm sai, phép kiểm đúng | Giữ phép kiểm và báo lỗi; không sửa nó cho xanh |

## 2. Kiểm sức bắt lỗi

- Lấy kết quả mong đợi từ hợp đồng, fixture đã biết hoặc dữ liệu nguồn trước khi xem đầu ra.
- Khi sửa assertion, chạy cả ca đúng và ca lỗi khả thi. Chưa rõ nó bắt được lỗi nào thì gieo một lỗi trong bản
  sao cô lập, xem lỗi hiện ở đúng assertion và xác nhận fixture nguyên bản vẫn qua. Không hạ điều kiện nghiệm
  thu để test xanh.
- Đối chiếu số test được chọn với số đã chạy. Giữ
  [trạng thái runner báo](../vink-engineering/references/verification.md#results), kể cả zero selection, timeout hoặc
  thiếu công cụ. Bằng chứng cũ chỉ dùng lại khi
  [đầu vào còn khớp](../vink-engineering/references/verification.md#evidence-handoff-and-provenance). Phép đo hiệu
  năng Web tra thêm [bản đồ baseline](../../../docs/engineering/web-performance-baseline.md#bản-đồ-baseline-theo-target-profile-và-sha)
  để không gộp khác target, profile, fixture hoặc SHA.
- Sửa công cụ thì giữ lỗi có thể chẩn đoán, exit status ổn định, thời gian chờ hữu hạn và nơi dọn fixture rõ ràng.
  Không đưa credential hay bản thảo vào thông báo chẩn đoán.

Chỉ đề xuất tự động hóa khi chỉ ra được lỗi hoặc chi phí lặp lại, sau khi xét lệnh, fixture và helper hiện có. Mở
[phương pháp đo](references/evaluation.md) khi cần so chi phí của một phép kiểm lặp lại hoặc so hướng dẫn trước/sau.

## 3. Bàn giao

Ghi owner đã sửa, đầu vào, lệnh đã chạy, ranh giới, kết quả và phần còn thiếu ở nơi sở hữu bằng chứng. Thay đổi chỉ
về tài liệu kiểm bằng `cargo xtask verify static docs`; thay đổi xtask chạy thêm `cargo xtask verify unit xtask`.
