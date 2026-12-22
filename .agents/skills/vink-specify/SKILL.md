---
name: vink-specify
description: Ghi quyết định sản phẩm Vink đã chốt vào đúng tài liệu sở hữu, viết đặc tả miền và đối soát tài liệu lệch với code hoặc với nhau. Không tự chốt quy tắc còn mở; phần đó dùng vink-shape.
---

# Vink specify

Mỗi thông tin có một nguồn sở hữu. Tìm nguồn trong
[bảng nguồn đặc tả](../../../docs/references/specification-ownership.md), sửa tại đó và dẫn link thay vì
chép lại. Chỉ mở tài liệu của miền đang đổi.

| Việc | Làm |
| --- | --- |
| Hiện trạng triển khai hoặc bằng chứng đổi | Cập nhật sổ triển khai của miền và phần việc còn lại; sửa [feature map](../../../docs/engineering/feature-map.md) khi hành trình hoặc phép kiểm đổi. Không tạo revision quyết định |
| Chủ sản phẩm vừa chốt hoặc đổi một quy tắc | [Ghi quyết định](#ghi-quyết-định), rồi cập nhật yêu cầu và đặc tả bị ảnh hưởng |
| Viết đặc tả mới | [Viết đặc tả](#viết-đặc-tả) theo độ sâu phù hợp |
| Code và tài liệu, hoặc hai tài liệu, nói khác nhau | [Đối soát](#đối-soát-khi-lệch) |

Yêu cầu có ID nằm ở TOML của miền; ví dụ và ngoại lệ ở Markdown. Sau khi sửa TOML, chạy
`cargo xtask specification render --write`, `cargo xtask specification validate` và đối chiếu bản đọc sinh ra.

Gặp câu hỏi sản phẩm chưa có lời giải (`open_product`), ghi lại, hỏi theo cách của
[vink-shape](../vink-shape/SKILL.md) và tiếp tục phần độc lập. Không tự chốt quy tắc sản phẩm.

## Ghi quyết định

Dùng [kho TOML](../../../docs/decisions/README.md) cho ID đã nhập và
[sổ kiến trúc](../../../docs/architecture/decision-log.md) cho D-01 và các spike. Quyết định chưa chuyển vào
kho thì ghi ở Markdown sở hữu, theo [mẫu bản ghi](references/spec-templates.md#1-mẫu-bản-ghi-quyết-định-decision-record).

1. `cargo xtask decision query <ID>` để lấy trạng thái, revision đang tra cứu, head và SHA.
2. Soạn payload theo [hợp đồng proposal](../../../docs/decisions/README.md#đề-xuất-một-revision): câu hỏi, lựa
   chọn, lý do, căn cứ, phần quyết định cũ bị thay và phần còn hiệu lực. Chạy
   `decision propose <ID> REV:SHA256 INPUT.toml`, rồi `decision diff`. Revision mới ở `PENDING`.
3. Chỉ chạy `decision signoff ID@rN SHA256 INPUT.toml`
   ([định dạng signoff](../../../docs/decisions/README.md#ghi-signoff-của-chủ-sản-phẩm)) khi chủ sản phẩm đã duyệt,
   từ chối hoặc ủy quyền quyết định cho **đúng revision đó**, trong phiên hiện tại hoặc trong brief/issue do chủ
   sản phẩm viết. Trích nguyên văn lời đó trong `source`. Không suy signoff từ việc được giao việc hay từ một review. Thiếu lời đó
   thì giữ `PENDING` và ghi phần còn chờ.
4. Giữ nguyên bytes của payload đã ký, signoff và bundle đã ghim; đổi nội dung bằng revision mới.
5. Sau signoff, đối chiếu tác động tới PRD, spec, code, evidence và cập nhật marker `active`.

Câu chữ trong tài liệu, commit và PR giữ đúng trạng thái registry: `PENDING` không viết thành đã chốt, merge
không phải signoff hay `Accepted`.

## Viết đặc tả

Thay đổi nhỏ chỉ cần vài dòng hoặc một bảng ngắn. Tính năng mới hoặc luồng nhạy cảm (xuất bản, kiểm duyệt, xóa
bài, tài khoản, AI) đi đủ bảy mặt trong [mẫu đặc tả](references/spec-templates.md#2-mẫu-đặc-tả-7-phần-theo-miền):
nghiệm thu, thuật ngữ, quyền, trạng thái, UX, dữ liệu và quyền riêng tư, triển khai và bằng chứng.

Giữ [bốn chiều trạng thái](../../../docs/README.md#bốn-chiều-trạng-thái) tách nhau. Khi thiết kế đi trước runtime,
ghi rõ target UX và hành vi đang chạy, dữ liệu mẫu và API thật, cùng các phụ thuộc runtime cần hoàn tất.

## Đối soát khi lệch

- Phân biệt quy tắc đang áp dụng, hiện trạng triển khai, lịch sử quyết định và bằng chứng lịch sử. Giữ SHA và
  môi trường của lần chạy cũ; ghi kết quả mới riêng.
- Tra revision hiện hành để biết bên nào đúng. Không sửa PRD để hợp thức hóa code khi chủ sản phẩm chưa xác
  nhận: ghi độ lệch ở mục hiện trạng và đưa vào câu hỏi cần chốt. Ví dụ, PRD ghi mật khẩu `≥ 10 ký tự` trong khi
  code đếm byte được chốt bằng `O-12@r2` rồi mới sửa code.
- Khi code sai so với quy tắc đã chốt, giữ nguyên tài liệu và sửa code nếu phạm vi cho phép.
- Kiểm cả đầu lẫn cuối tài liệu và PRD với registry để không còn hai đoạn mâu thuẫn.

Khi việc chia thành nhiều PR hoặc phiên, chỉ định **một** nhánh sở hữu PRD/registry dùng chung, hoặc chốt đặc tả
chung trước khi tách nhánh. Đối chiếu quyết định và PR đã merge từ phiên trước khi tiếp tục.

Kết thúc bằng tài liệu đã sửa, trạng thái xác nhận và các điểm còn mở. Khi sửa chính vink-shape hoặc
vink-specify, thử lại [các tình huống mẫu](references/scenarios.md).
