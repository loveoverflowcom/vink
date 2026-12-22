---
name: vink-ui-capture
description: Chụp UI Vink từ app, component hoặc preview đang chạy, từ một ảnh lẻ tới bundle hiện trạng có manifest, navigation, token và coverage. Chỉ ghi nhận, không đánh giá; review dùng vink-ui-inspector, upload bundle có sẵn dùng vink-ui-evidence-drive.
---

# Vink UI Capture

Ghi lại UI đang chạy đúng phạm vi được giao. Chụp không tự thành audit, không kết luận PASS/FAIL và không sửa UI.

## Chọn đầu ra

| Yêu cầu | Đầu ra | Mở thêm |
| --- | --- | --- |
| Một hoặc vài ảnh để xem ngay | PNG và vài dòng nguồn gốc: SHA và dirty status, host/build, route hoặc scenario, state, auth/fixture, viewport, theme, text scale, đã mở ảnh hay chưa. Không lập manifest, không quét surface khác | Không |
| Ảnh để review ở lượt khác, làm bằng chứng AC hoặc upload Drive | Bundle đúng phạm vi đó | [Contract bundle](references/evidence-contract.md) |
| Hiện trạng một nhóm màn hoặc toàn UI | Bundle kèm inventory và ma trận dự kiến lập **trước** khi chụp; mục chưa chụp vẫn ghi lý do | Contract và [ma trận thu thập](references/capture-surfaces.md) |
| Spec có invariant hoặc review cần số đo | Thêm số đo cho đúng vùng đó, cùng lượt render | [Số đo anchor](references/anchor-measurements.md) |

Phạm vi của người dùng được ưu tiên. Không gọi một mẫu nhỏ là toàn bộ coverage.

## Trước khi chụp

- **Xác định thứ đang chạy.** Ghi repo, branch, full SHA, dirty status và build thật. Mặc định đối chiếu `develop` nhưng không
  checkout đè công việc hiện tại; được giao branch/worktree khác thì chụp đúng nó. Không gắn SHA đọc từ Git cho process chưa xác
  minh.
- **Gọi đúng loại bề mặt:** `product`, `component-preview`, `screen-recipe`, `diagnostic-host`, `design-reference`. PRD hay ảnh
  thiết kế không phải màn đã triển khai. Web responsive, CMP Desktop/off-screen và Android/iOS là các môi trường riêng. Compile
  native không chứng minh app chạy.
- **Dùng dữ liệu tổng hợp và fixture cục bộ có sẵn.** `VINK_DEV_PRINCIPAL` là `local-fixture`, không phải `authenticated`; màn tài
  khoản đối chiếu [Auth Web](../../../docs/domains/accounts/web-authentication.md). Bề mặt chưa có ghi `NOT_IMPLEMENTED`, không dựng
  auth giả.
- **Dùng runner và lệnh hiện có** ([scenario Web](../../../docs/engineering/scoped-workflows.md#scenario-web-và-setup),
  [host native](../../../docs/engineering/README.md#host-chẩn-đoán-ui-native)). Không reset DB, đổi seed dùng chung, chạy migration
  trên môi trường khác hay thêm capture runner chỉ cho lần này. Thiếu browser/emulator thì làm tiếp phần độc lập.
- **Staff chụp trên host Admin riêng** bằng `admin-system` hoặc `admin-analytics`; ghi URL chuẩn, trạng thái phiên và focus sau Back.

## Khi chụp

1. Đợi app-ready/hydration, font và layout ổn định; ghi điều kiện chờ và motion. Chụp PNG viewport, thêm full-page khi phần cuộn có
   ý nghĩa và giữ hai loại riêng.
2. Lớp phủ neo theo viewport (dialog, sheet) chụp ở viewport thật. Nội dung dài hơn khung cần đủ tile hoặc ghi `partial`.
3. Trạng thái tương tác (pressed, focused, dragging, sheet mở, loading gate, reduced motion) ghi vào metadata cùng vị trí con trỏ/hover
   còn lại và vị trí cuộn riêng. Điều hướng ghi trạng thái trước/sau; cạnh đã thao tác là `observed`, cạnh chỉ đọc mã là
   `source-only`.
4. Component giữ catalog ID, scenario ID, renderer và owner; recipe mang nhãn mẫu. Không sửa token để khớp ảnh thiết kế.
5. Mở từng ảnh sẽ dùng: không trắng, đúng màn, đúng theme, không lẫn prototype. `CAPTURED` chỉ nói đã có ảnh; `inspected` ghi riêng.
   Ảnh lỗi giữ đúng state lỗi. Ảnh tĩnh không chứng minh lưu, accessibility, IME, độ mượt hay cử chỉ.

## Lưu và bàn giao

Ghi vào `target/ui-evidence/<run_id>/` hoặc thư mục người dùng chỉ định, không vào thư mục tracked của repo. Trên runtime có browser
sandbox, giữ provenance gốc khi gom file. Báo cáo tiếng Việt: số dự kiến/đã chụp/đã mở, gap và cách tái hiện. Không xoá bundle hay
worktree khi bản local còn là bản duy nhất.

Yêu cầu gồm cả upload thì đưa bundle này sang [vink-ui-evidence-drive](../vink-ui-evidence-drive/SKILL.md), không hỏi lại quyền đã có.
Yêu cầu gồm cả review thì đưa sang [vink-ui-inspector](../vink-ui-inspector/SKILL.md). Không có hai yêu cầu đó thì dừng ở ảnh và đường
dẫn local.
