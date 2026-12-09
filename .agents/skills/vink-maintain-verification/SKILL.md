---
name: vink-maintain-verification
description: Maintain Vink's feature map and verification guidance against current routes, code, tests and command owners. Use when requested to refresh verification, investigate stale coverage or improve a repeated checking workflow; routine feature implementation uses vink-engineering's verification guide.
---

# Bảo trì kiểm chứng Vink

## Lần từ điều cần chứng minh đến phép kiểm

1. Ghim SHA, thay đổi cục bộ liên quan, selector, fixture và target. Lần từ điểm vào qua caller,
   dữ liệu/quyền, trạng thái quan sát được và assertion hiện có. Phân biệt SSR công khai, API
   riêng tư và tương tác sau hydrate khi chúng ảnh hưởng đến kết luận.
2. Chọn đúng nguồn. [Feature map](../../../docs/engineering/feature-map.md) sở hữu hành trình,
   precondition và coverage. [Scoped workflows](../../../docs/engineering/scoped-workflows.md)
   sở hữu lệnh và selector. [xtask](../../../xtask/src/main.rs) sở hữu việc thực thi.
   [Development](../../../docs/engineering/README.md) sở hữu setup, còn [local resource budget](../../../docs/engineering/local-resource-budget.md)
   sở hữu giới hạn host. Tra [nguồn đặc tả](../../../docs/references/specification-ownership.md)
   khi kết quả mong đợi phụ thuộc yêu cầu hoặc hiệu lực quyết định.
3. Phân loại chỗ lệch: mô tả cũ, thiếu assertion, môi trường không hỗ trợ, công cụ thiếu ổn
   định hoặc lỗi sản phẩm. Sửa ở owner tương ứng và giữ điều cần chứng minh. Khi selector hoặc caller
   đổi, kiểm plan với selector tường minh và cập nhật [fixture của planner](../../../xtask/src/changed/rules.rs)
   nếu đường dẫn đổi owner. Khi di chuyển fixture hoặc xóa route/asset, giữ assertion ở đúng
   [ranh giới Web/Preview/Test](../../../docs/engineering/web-preview-boundary.md).

## Kiểm sức bắt lỗi

- Lấy kết quả mong đợi từ hợp đồng, fixture đã biết hoặc dữ liệu nguồn trước khi xem đầu ra.
  Chọn phép kiểm nhỏ nhất đi qua ranh giới quyết định kết quả. Với thay đổi chỉ về tài liệu,
  kiểm diff, link và metadata bằng `verify static docs`. Tra [hướng dẫn chọn bằng chứng](../vink-engineering/references/verification.md#select-evidence-by-the-claim)
  khi kết luận phụ thuộc PostgreSQL thật, trình duyệt, invariant hoặc replay.
- Khi sửa assertion, chạy ca đúng và ca lỗi khả thi. Ưu tiên tái hiện lỗi trước khi sửa. Nếu
  chưa rõ assertion sẽ bắt được lỗi nào, gieo một lỗi có chủ đích trong bản sao/fixture cô lập
  và kiểm lỗi xuất hiện ở đúng assertion. Xác nhận fixture nguyên bản vẫn qua. Không hạ điều
  kiện nghiệm thu để làm test xanh.
- Đối chiếu số test được chọn với số đã chạy. Giữ trạng thái [runner báo](../vink-engineering/references/verification.md#results)
  và ghi nguyên nhân riêng, kể cả zero selection, timeout hoặc thiếu công cụ. Plan, cache hit,
  bằng chứng sai target và bằng chứng hết hiệu lực chưa xác nhận kết quả ở đầu vào hiện tại; với
  hiệu năng Web, tra [bản đồ baseline Web](../../../docs/engineering/web-performance-baseline.md#bản-đồ-baseline-theo-target-profile-và-sha)
  để không gộp phép đo khác target, profile, fixture hoặc SHA.
  Khi tái dùng, đối chiếu [đầu vào và provenance](../vink-engineering/references/verification.md#evidence-handoff-and-provenance)
  với điều cần chứng minh.

Chỉ đề xuất tự động hóa khi chỉ ra được lỗi hoặc chi phí lặp lại. Kiểm khả năng dùng lệnh,
fixture và helper hiện có trước. Ghi đầu vào, lệnh đã chạy, ranh giới, kết quả và phần còn thiếu
ở nơi sở hữu bằng chứng. Khi sửa công cụ, giữ lỗi có thể chẩn đoán, exit status ổn định, thời
gian chờ hữu hạn và trách nhiệm dọn fixture rõ ràng. Không đưa credential hay bản thảo vào
thông báo chẩn đoán. Chỉ cập nhật tài liệu lệnh khi hợp đồng đổi.

Mở [phương pháp đo và đánh giá skill](references/evaluation.md) khi cần cân nhắc chi phí của một
phép kiểm lặp lại, thử sức bắt lỗi của assertion còn nghi vấn hoặc so sánh hiệu quả hướng dẫn
trước/sau.
