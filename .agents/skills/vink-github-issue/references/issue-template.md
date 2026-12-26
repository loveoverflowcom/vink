# Mẫu issue Vink

Tiêu đề nêu nơi xảy ra và kết quả cần đạt. Mỗi tiêu chí nghiệm thu (AC) có một ID ổn định.
Dùng `→` cho thứ tự thao tác, `⇒` cho hệ quả cần thấy, `∧` khi phải đạt cả hai điều kiện.
Dùng lời thường nếu ngắn hơn. Với ngưỡng đo, ghi đơn vị và chỉ dùng giá trị có nguồn.

Ví dụ kiểm [WR-01](../../../../docs/domains/writing/README.md#wr-01) khi mất mạng

- `AC-01` — Mở nháp → ngắt mạng → gõ thêm “Mưa” → bấm Lưu ⇒ giữ nguyên toàn văn ∧ hiện “Mất kết nối”.
- `VERIFY AC-01` — Trong [ca mất mạng của Bàn viết](../../../../apps/vink-web/e2e/browser-smoke.mjs),
  so toàn văn ngay trước khi bấm Lưu với nội dung sau lỗi và đọc trạng thái trên màn hình.

## Nội dung để đăng

Thay phần trong ngoặc vuông bằng dữ kiện hoặc `UNKNOWN`. Bỏ khung Markdown ngoài cùng.
Giữ các ô `- [ ]` ngoài khối SudoLang. Dùng cùng ID cho tiêu chí và phép kiểm hồi quy tương ứng.
Trong mỗi prompt sao chép riêng, kể cả issue con, giữ đủ nghĩa của `ISSUE_PROGRESS`.
Đối chiếu ID và nội dung giữa `ACCEPTANCE`, `VERIFY` và checklist trước và sau khi ghi.

````markdown
<!-- VINK_GITHUB_ISSUE_V1 -->

## Vấn đề
[Đối tượng bị ảnh hưởng, cách tái hiện, thực tế và nguồn hoặc giới hạn xác minh.]

## Nghiệm thu
- [ ] AC-01 — [Điều kiện → thao tác ⇒ kết quả quan sát được]

## Prompt triển khai
```sudolang
VINK_PROMPT_INPUT_V1
REPOSITORY: loveoverflowcom/vink
BASE: [nhánh tích hợp]
SNAPSHOT: [SHA đã đọc, thay đổi cục bộ hoặc nguồn còn thiếu]
TARGET_ENVIRONMENT: UNKNOWN đến khi agent kiểm tra máy thực thi
GOAL: [ai cần đạt điều gì]
SCOPE: [phạm vi, phần loại trừ, nhánh và số PR nếu đã giao], issue_url: UNBOUND
SOURCES_AND_OWNERS: [ID yêu cầu, đường dẫn đến nơi gọi, mã sở hữu và test liên quan]
ACCEPTANCE:
  AC-01: [cùng tiêu chí với checklist, đủ nghĩa khi tách khỏi issue]
VERIFY:
  AC-01: [lệnh hoặc kịch bản local ⇒ dấu hiệu chứng minh tiêu chí]
  GITHUB_CI: NOT_REQUIRED
  Không kiểm, chờ hoặc chạy lại GitHub Actions.
AUTHORIZED_ACTIONS: [quyền thực của người nhận, tách sửa mã, Git, tick, bình luận và đóng]
  Đọc prompt này không cấp thêm quyền.
ISSUE_PROGRESS:
  Sau mỗi mốc có bằng chứng mới, khi bị chặn và trước bàn giao, đọc lại issue, bình luận và PR.
  Giữ ID, nghĩa, dấu tick hợp lệ và chỉnh sửa đồng thời. Thiếu bằng chứng thì giữ mở.
  Được giao tick ∧ AC đủ bằng chứng ⇒ tick ngay AC đó.
  Được giao bình luận ∧ có thay đổi đáng kể ⇒ báo một lần, ghi AC, SHA, diff, lệnh, môi trường, kết quả, bước tiếp.
  Được giao đóng ∧ mọi AC bắt buộc và điều kiện bàn giao đều đạt ⇒ đóng với lý do completed.
  Xét từng issue con riêng. Báo mốc lên epic nếu được giao. Epic còn cần bằng chứng tích hợp toàn luồng.
  Đọc lại sau mỗi lần ghi. Nếu thiếu quyền hoặc ghi lỗi, trả phần đã xác nhận và phần đề xuất còn lại.
HANDOFF: [lựa chọn và lý do, link, kết quả theo AC, giới hạn và cách tiếp tục]
```
````

## Chỉ thêm khi liên quan

Mở rộng **trong prompt** theo [mẫu VINK_PROMPT_INPUT_V1](../../vink-prompt/references/prompt-template.md).
Giữ các trường và nguồn lịch sử khi sửa issue.

- `DECISIONS` — Ghi [current và head](../../../../docs/decisions/README.md#tra-cứu-theo-phạm-vi-công-việc)
  kèm ID@revision, trạng thái, nguồn và SHA. Giữ `PENDING` khi chưa ký. Với `open_product`,
  nêu người quyết định, AC phụ thuộc và phần có thể tiếp tục.
- Trong `DECISIONS.open_technical`, đặt ID riêng (`CHOICE-01`, `CHOICE-02`…) cho từng lựa chọn
  quan trọng còn `OPEN`. Nêu 2–3 hướng khả thi kèm điều kiện chọn, đánh đổi và phép kiểm phân biệt
  cho từng hướng. Nếu chỉ có một hướng hợp lệ, ghi ràng buộc.
  Agent triển khai tự chọn và giải thích. AC đánh giá kết quả, không ép hướng ưu tiên.
- UI dùng `LAYOUT_SPEC`, thêm `UX_CRITERIA` khi cần. Ghi nguồn, revision và `NOT_INSPECTED` cho ảnh chưa xem.
- Khi thêm hoặc đổi icon, dẫn [đặc tả biểu tượng](../../../../docs/design-system/README.md#biểu-tượng)
  và ghi vào AC hình cần thấy trước và sau thao tác. Nút thường giữ nét viền kể cả khi bật.
  Trên thanh dưới và rail, chỉ đích đang chọn được tô đặc. Trong `VERIFY`, kiểm cả đích cũ
  và đích mới khi chuyển mục, hoặc trạng thái chờ và xác nhận nếu là nút bật/tắt.
- Nhiều issue thì ghi quan hệ cha con, thứ tự phụ thuộc, người tích hợp và ca nghiệm thu toàn luồng.
  Với `BLOCKERS`, ghi AC bị chặn, điều kiện còn thiếu và phép kiểm để tiếp tục.
