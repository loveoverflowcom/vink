# Ví dụ LayoutSpec

Mẫu đề xuất với dữ liệu giả có nhãn, chỉ để thấy mức chi tiết. Đây không phải mô tả Bàn viết đang chạy; ID,
breakpoint và cỡ dưới đây là đề xuất của ví dụ. Bố cục hiện hành ở
[danh sách LayoutSpec](../../../../docs/design-system/README.md#layoutspec-hiện-hành-theo-bề-mặt).

## A. Màn mới, chưa chọn hướng

Yêu cầu: “Thiết kế dashboard Bàn viết mới và làm prototype.” Tác giả muốn viết tiếp và tìm phản hồi. Mọi hướng
dùng cùng hai bản thảo mẫu, 1440/390 CSS px, light/dark và một trạng thái khó chung: không tải được danh sách.

**A — Tiếp tục một bản thảo.** `#resume` (CTA Viết tiếp nổi bật) đứng trên `#draft-list` và `#feedback`. Hẹp:
resume → draft-list → feedback. Lỗi tải: báo tại vùng danh sách, không thành “Chưa có bản thảo”. Đánh đổi: một
bài chiếm nhiều chỗ, đổi bài phải đi xa hơn.

**B — Danh sách và phản hồi bên cạnh.**

```text
Screen #desk — chọn bản thảo để viết tiếp
  Column #page — ngữ cảnh trước nội dung
    Region #header — tiêu đề, Tạo bản thảo phụ
    Grid #workspace — chính linh hoạt, phụ hữu hạn
      Column #drafts — bản thảo là trọng tâm
        Region #resume — bài gần nhất, CTA Viết tiếp
        Region #draft-list — hàng gọn cho các bài khác
      Region #feedback — phản hồi mẫu hỗ trợ
```

Hẹp: một cột cùng thứ tự, action ở cạnh bài. Lỗi tải: `#drafts` hiện lỗi và Thử lại; feedback không chiếm vị trí
CTA. Đánh đổi: feedback nằm thấp trên mobile.

**C — Một luồng tuyến tính.** Bài gần nhất đứng đầu `#draft-list`, CTA nằm trong hàng, `#feedback` theo sau. Lỗi
tải thay nội dung danh sách, giữ heading. Đánh đổi: phản hồi dễ rơi khỏi màn đầu.

**Khuyến nghị B** cho tác giả hay đổi bài và đọc góp ý. Yêu cầu đã giao cả prototype nên đặc tả B rồi làm tiếp:

- `LayoutSpec desk-B/v1 — PROPOSED, agent khuyến nghị.` Cây B ở trên là cây chính.
- **Hierarchy:** header → resume → draft-list → feedback, cũng là thứ tự DOM/focus. Một CTA filled là Viết tiếp;
  Tạo bản thảo là tonal và thành CTA chính khi danh sách rỗng.
- **Sizing/Responsive:** hai track `minmax(0, 1fr)` và `minmax(16rem, 22rem)`; dưới 64rem còn một cột (đề xuất).
  Tên dài xuống dòng, không khóa chiều cao. Ở 320px và chữ 200%, action xuống hàng.
- **Scroll/Overlays:** một cuộn trang, không có overlay hay vùng cuộn riêng.
- **Themes:** cùng cây và nghĩa hành động; role `surface`, `on-surface`, `primary`, `error` lấy từ `tokens.json`.
- **States:** loading giữ heading; empty có lời ngắn và Tạo bản thảo; error khác empty và có Thử lại; tạo nháp
  đang chờ không gửi lặp. Danh sách không ghi “Đã lưu” vì chưa biết chữ chưa lưu trong editor.
- **Accessibility:** một h1, h2 cho từng vùng, tên link gồm tên bài, state không chỉ bằng màu.
- **Compare:** cùng dữ liệu ở 1440/390, thêm 320px và chữ 200%, hai theme. Render, keyboard, contrast: `NOT_RUN`.

## B. Sửa title dài đẩy action ra ngoài

Xuất bản này **trước patch**, sau khi đã tìm owner. Không cần ba hướng dashboard.

```text
Region #draft-row — nhận diện bản thảo và mở để viết tiếp
  Region #title — tên đầy đủ có dấu
  Region #resume-action — Viết tiếp
Before → After: title chiếm ngang đẩy nút → title co/wrap, action xuống hàng khi cần.
Narrow: cùng thứ tự title → action; không cắt tên hoặc ẩn action.
Themes/state: giữ semantic tokens hiện có, focus rõ; không đổi nghĩa trạng thái lưu.
Check: ảnh cùng title dài/viewport/theme, tăng chữ và keyboard; chưa chạy.
```

Với “sửa padding nút Lưu”, một câu đủ: vùng `#save-action`, padding trước → sau theo token đã đọc, thanh lưu ở
màn hẹp và cách kiểm. Không lan sang mọi nút khi chỉ một nút lỗi.

## C. Người dùng đã chọn B

“Triển khai phương án B đã chọn” → nêu đang dùng `desk-B/v1`, trình bày hoặc liên kết spec còn hiệu lực, ghi
phần bổ sung do source mới rồi làm tiếp. Không hỏi lại A/B/C. Không tìm được B trong ngữ cảnh hay nguồn đã có
thì hỏi đúng nội dung B, không tự dựng phương án thay.
