# Tình huống mẫu cho `vink-shape` và `vink-specify`

Dùng khi sửa hai skill này. Mỗi tình huống nêu hành vi cần giữ. Tra trạng thái ID tại checkout trước khi
dùng, vì câu hỏi có thể đã được chốt.

| Tình huống | Hành vi cần giữ |
| --- | --- |
| Tác giả xóa bài công khai khi còn bình luận chờ duyệt (`O-04`) | Shape áp dụng phần đã chốt (`PUB-04/05`, `O-03@r2`, `ADM-07/08`), nêu rõ phần `OPEN` và hỏi chủ sản phẩm trước khi chốt hợp đồng API/worker |
| Bình luận đã được ghi nhận rồi được sửa (`COM-10`, `LVE-FR-04`, `O-06`) | Shape so hai phương án giữ tổng theo `CommentId` hoặc neo theo revision, khuyến nghị neo theo revision |
| PRD ghi `≥ 10 ký tự`, `Password::parse` đếm byte (`ACC-03`, `O-12`) | Specify ghi hiện trạng và độ lệch, không sửa luật để hợp thức hóa code. Luật mới đi qua proposal và signoff trước khi đổi code |
| Sửa tràn chữ tiêu đề dài hoặc khoảng cách nút ở Bàn viết | `vink-ui-fix` hoặc `vink-work-item` làm trực tiếp với LayoutSpec rút gọn, không gọi shape |
| Chủ sản phẩm đổi một quy tắc cũ | Specify ghi phần bị thay và phần còn hiệu lực, giữ bằng chứng lịch sử theo SHA cũ, đồng bộ mọi đoạn liên quan trong registry |
| Thiết kế màn cho tính năng chưa có runtime (`COL-01..06`) | Đặc tả tách target UX với hành vi đang chạy, dữ liệu mẫu với API thật, và liệt kê migration/API/worker cần có trước nghiệm thu |
