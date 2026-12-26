# LayoutSpec · Bộ chọn ảnh đại diện Compact

Chính chủ đang ở Chỉnh hồ sơ (`/me/edit`). Người dùng có thể xem trước, chọn, đổi hoặc bỏ
ảnh đại diện công khai. Bấm **Lưu** mới ghi dữ liệu. Bố cục Compact được duyệt ngày 02/12/2026
trong phiên triển khai [PR #777](https://github.com/loveoverflowcom/vink/pull/777).
Thiết kế picker r1 cung cấp đường dẫn, trạng thái tương tác và bộ ảnh Pilot B đã duyệt.
[Thiết kế r1 trong #762](https://github.com/loveoverflowcom/vink/issues/762).
Catalogue và hợp đồng chuyển tiếp thuộc [#760](https://github.com/loveoverflowcom/vink/issues/760)
và [#761](https://github.com/loveoverflowcom/vink/issues/761).
[Bàn giao r1](https://docs.google.com/document/d/1xNyad5SmIogfv-zQzgmRmPkSLGvEAVJKS4IuqvTzm_Q/edit) ·
[41 frame](https://drive.google.com/drive/folders/1K2D82HoKNrnuShzP03ZR8qFrq8sVTAt9) ·
[Digest và revision](https://drive.google.com/file/d/1OgeFeuHjePYXZG1k8RosAAqRicPxes57/view).

```text
#edit-profile
  #avatar-hero — Avatar 112, nút bút chì 40 trong vùng bấm 48, bút danh, @địa chỉ, tên mẫu, status
  #profile-fields — Bút danh, Giới thiệu, lối đổi địa chỉ theo luồng hiện hành
  #quyen-rieng-tu — Ảnh đại diện · Luôn công khai, các nút quyền còn lại
#avatar-picker — Dialog rộng tối đa 36 rem; sheet đáy dưới 760 CSS px
  #avatar-picker-title — Ảnh đại diện, nhận focus khi mở
  #avatar-public-info — icon info outlined cạnh tiêu đề, mở tooltip qua hover, focus hoặc nhấn
  #avatar-picker-scroll — cuộn riêng
    #avatar-conflict — hiện bản hiện hành và bản chọn, hai hướng xử lý
    #avatar-preview — Avatar 64, tên, cảnh báo nếu mẫu đã ngừng phát hành, Bỏ ảnh
    #avatar-filters — Tất cả và các chip chủ đề, một hàng cuộn ngang không thanh cuộn, mép mờ và nút ‹ ›
    #avatar-grid — danh sách ô radio, skeleton hoặc lỗi + Thử lại
  #avatar-picker-actions — phản hồi lỗi khi cần, Hủy và Lưu
```

- **Owner.** Chỉnh hồ sơ giữ trigger, preview, lọc và luồng xác nhận. Profile API cấp mẫu
  và version cùng receipt. Dùng Avatar/ImageState, Dialog, Button và IconButton của UI System.
  FilterChip dùng kiểu chip Khám phá.
  RadioTile quản lý role, checked và tabindex, còn nội dung ô và lưới thuộc Chỉnh hồ sơ.
- **Responsive.** Từ 760 px, overlay căn giữa. Dưới 760 px, sheet sát đáy.
  Dialog cao 36rem trong giới hạn 88dvh và lề màn hình, sheet cao 85dvh. Giữ chiều cao khi
  tải, đổi chủ đề hoặc hết mẫu. Vùng giữa cuộn độc lập và chừa chỗ dưới hàng cuối cho tên
  mẫu khi rê chuột hoặc focus bằng bàn phím. Chip luôn cuộn
  ngang một hàng và focus đưa chip vào khung nhìn, cách mép mờ. Hàng chip ẩn thanh cuộn của
  trình duyệt. Mép còn chip khuất mờ dần vào nền và có nút tròn ‹ hoặc › cuộn thêm khoảng ba phần
  tư khung; hết chip ở phía nào thì nút phía đó ẩn. Con lăn chuột cuộn hàng chip khi còn chip
  khuất theo hướng lăn, tới đầu hàng thì trả cuộn cho dialog. Cảm ứng và touchpad vuốt trực
  tiếp. Nút chỉ phục vụ con trỏ: không nhận focus, không vào cây trợ năng vì bàn phím và trình
  đọc màn hình đã đi qua từng chip. Cạnh avatar preview dành cho tên và trạng
  thái. Khi hẹp, Bỏ ảnh xuống dưới phần chữ. Lưới dùng ô 68 px với khoảng cách 8–12 px, co cột
  theo chiều rộng. Hủy và Lưu nằm ngoài vùng cuộn. Ở 320 px và chữ 200%, nhãn hai nút
  nằm trọn một dòng và nút Lưu có thêm chiều ngang cho icon.
- **Theme.** Preview dùng mặt nền `surface-container-high` của dialog. Tooltip dùng màu
  nghịch đảo của UI System và giải thích việc hiển thị công khai trước khi lưu.
  Footer liền mặt nền. Bỏ ảnh dùng Text Button có icon, Lưu dùng Filled Button bo tròn theo
  token chung và có icon Check. Ảnh có viền công năng 1 px dùng on-surface với độ đậm 10%
  sáng và 12% tối. Ô được chọn chuyển từ tròn sang vuông bo góc `radius-lg`: viền primary ôm sát ảnh, không khe; góc ảnh luôn bằng góc viền trừ độ dày viền trong suốt chuyển động. Dấu chọn nằm ở góc dưới phải, tách khỏi viền bằng màu nền dialog. Chạm không hiện lớp tô vuông của trình duyệt.
- **Interaction.** Open focus vào tiêu đề, Tab giới hạn trong modal, Hủy/Escape/Back/scrim
  bỏ preview và trả focus. Bộ chọn thêm một mục lịch sử cùng URL để Back hoạt động cả khi mở
  trực tiếp Chỉnh hồ sơ. Khi đang lưu hoặc đối soát, đóng bị giữ lại. Chọn ô bằng click,
  touch, Space/Enter. Mũi tên và Home/End di chuyển focus. Chọn chủ đề không đổi preview.
  Mỗi ô có tên tiếp cận. Reduced motion tắt chuyển động khi đổi mẫu.
- **Tải và lỗi.** Chỉ đọc catalogue khi mở picker. Skeleton có độ trễ 300 ms, lỗi đọc có
  Thử lại. Bản xem trước chỉ hiện tên và cảnh báo ngừng phát hành nếu có. Lưu chỉ bật khi có
  thay đổi, kể cả ý định bỏ ảnh. Khi đang lưu hoặc đối soát, spinner thay icon Check.
  Lỗi lưu giữ preview và hiện gần nút. Khi mất ACK, đối soát receipt trước khi xác nhận.
  Khi version đổi, chủ chọn lưu lại ảnh đang xem hoặc dùng bản hiện hành. Mẫu đã ngừng phát hành còn
  hiển thị với người đang dùng và không xuất hiện trong ô chọn mới. Ảnh lỗi, ID lạ, mẫu bị gỡ
  dùng fallback chữ cái. Danh tính đã xóa hoặc neutral giữ biểu tượng người.
- **Sau lưu.** Đóng picker và trả focus về nút bút chì, thông báo kết quả một lần. Hồ sơ,
  điều hướng, byline, bình luận, Khám phá, tìm tác giả và thông báo dùng cùng luật ảnh/fallback.

Đối chiếu trạng thái tương tác từ các frame D02/D08, M02/M07, S02/S04, T02 và avatar
trên các bề mặt từ D14/M10. Bố cục phần picker theo Compact. Kiểm sáng/tối, 320/390/834/1280 px,
chữ 100/150/200%, focus, touch và thao tác Back.
