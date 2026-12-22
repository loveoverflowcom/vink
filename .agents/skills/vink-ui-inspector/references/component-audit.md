# Kiểm nhiều thành phần và so với thiết kế

Dùng cho toàn màn, nhiều state, báo cáo coverage hoặc đối chiếu reference. Review một ảnh hay một control không cần trang này.
Tiêu chí đạt/không đạt lấy từ [rubric](../../vink-ui-design/references/ux-quality.md#1-rubric-theo-loại-trải-nghiệm).

## Inventory

Thành phần là vùng thị giác, semantic hoặc tương tác có vai trò riêng và có thể sai độc lập, không phải mọi DOM node. Đặt ID như
`desk.save-status`, `reader.poem-body`, `nav.preferences`.

| Trường | Ghi gì |
| --- | --- |
| ID / parent | ID ổn định, vùng chứa |
| Vai trò / state | Việc component giúp làm và trạng thái nhìn thấy |
| Vị trí | Mô tả vùng; bbox và đơn vị nếu đã đo |
| Evidence | Ảnh đã mở, source đã đọc hoặc thao tác đã quan sát |
| Source locator | Verified, candidate hoặc unknown; ảnh không xác định tên component code |
| Coverage | Inspected, partial, blocked, not-run hoặc excluded cùng lý do |

Pattern lặp phân tích chung một lần, nêu riêng instance lệch. Không ghi component “PASS toàn bộ” khi mới xem một state. Phạm vi quá
lớn thì báo phần đã kiểm và chưa kiểm, không âm thầm bỏ yêu cầu.

## So sánh reference

Ghi nguồn, revision, trạng thái duyệt và phần áp dụng, trên cùng viewport/theme/state. Mỗi vùng: `MATCH`, `DEVIATION`,
`INTENTIONAL_DIFFERENCE`, `INCONCLUSIVE`, `NOT_COMPARED`.

- Có [LayoutSpec](../../vink-layout-spec/references/layout-spec.md#đối-chiếu) thì giữ ID vùng và so cha–con, thứ tự đọc, CTA,
  responsive, theme và state. Nêu chỗ lệch có lý do, không chỉ so pixel.
- Thiếu spec thì inventory kèm cây quan sát là bằng chứng về thứ đang đọc, không là thiết kế đã duyệt. Không suy ra viewport khác
  hay DOM/focus từ một ảnh.
- Không phóng, cắt, mask hay đổi baseline để metric đẹp hơn. Đã có policy pixel comparison thì giữ cho lần recheck hoặc nêu lý do
  đổi. Pixel diff không định mức UX và không bắt hai viewport giống nhau từng pixel.

## Kịch bản Vink có thể chọn

| Kịch bản | Evidence phù hợp | Giới hạn |
| --- | --- | --- |
| Khám phá 0/3 bài | Ảnh từng state: lời dẫn, empty, CTA, danh sách hữu hạn | Dữ liệu mẫu có nhãn; không giả traffic |
| Reader thơ/tản văn | Hẹp/rộng, light/dark, tăng chữ | Không chứng minh screen reader |
| Bàn viết lưu/conflict | Gõ, lưu, reload, hai tab trên fixture được phép | Chỉ có ảnh thì chỉ review copy/hierarchy; không ghi vào production để lấy chứng cứ |
| Toolbar khi mở bàn phím | Recording hoặc runtime trên thiết bị có tên | Resize desktop không phải IME mobile |
| Feedback intent | Tín hiệu hiển thị và khả năng phản hồi theo quyền | Gửi comment cần phạm vi được giao |
| r1 công khai, r2 đang chờ | Source hoặc fixture state cùng render | Demo không phải luồng publication đang chạy |

Tương tác (focus, sheet, reduced motion, tìm kiếm giật) xem
[bằng chứng cần quan sát](../../vink-ui-design/references/interaction-ux.md#bằng-chứng-theo-loại-tương-tác).

## Hai ca hay nhầm

| Ca | Geometry | Visual | Ghi thế nào |
| --- | --- | --- | --- |
| Các nút nằm trọn trong panel nhưng hai nút cùng mức nhấn, spec ghi một hành động chính | `PASS` | `FAIL` theo `Hierarchy` | Finding Visual; số đo không bác được |
| Tiêu đề bị cắt dấu ở chữ 200% nhưng tổng thể trông cân đối | `FAIL` nếu spec có invariant, nếu không là finding về chữ | Chưa kết luận | Mở ảnh cận cảnh; “trông đẹp” không phải đạt |

## Chi tiết finding

- **Evidence/metric:** capture ID của ảnh sạch và số đo anchor kèm đơn vị, `measured`/`derived` nếu có. Chưa đo thì mô tả bằng lời.
- **Owner or cause:** `verified` hoặc giả thuyết có nhãn. Chỉ đề xuất sửa tới thuộc tính code khi nguyên nhân đã xác minh. Đường
  dẫn/dòng chỉ ghi khi đã đọc.
- **Recheck:** cùng scenario/target/điều kiện, nêu chiều kết quả bị ảnh hưởng.
- Thẩm mỹ thuần khi chưa có mốc duyệt là `Đề xuất` hoặc `NEEDS_HUMAN_DESIGN_DECISION`.

Báo cáo: kết luận có giới hạn → finding tác động lớn → bảng inventory/coverage nếu cần → nguồn và gap. Không ép xuất file khi người
dùng chỉ cần phản hồi trong chat. Preview do công cụ ảnh sinh không phải screenshot app.
