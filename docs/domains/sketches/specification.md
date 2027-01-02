# Nét · đặc tả bản thử

Nét là bài đọc ngắn theo từng khung do Vink biên tập. Mỗi bài giúp người đọc nhận ra một thủ pháp văn chương
rồi mời họ viết thử. Yêu cầu có ID nằm ở [trang miền](README.md). Trang này giữ quyền, vòng đời, các mốc thử và
điểm còn mở. Phương án kỹ thuật, API và LayoutSpec sơ bộ ở
[#1510](https://github.com/loveoverflowcom/vink/issues/1510).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Chủ sản phẩm đã trả lời các điểm ở phần A của [VDR-SKETCHES@r1](../../decisions/proposals/sketches/VDR-SKETCHES.r1.toml) ngày 01/01/2027. Revision này vẫn `PENDING`, chưa được ký |
| Kiến trúc | Chưa chọn nơi lưu và cách phục vụ HTML. Các phương án ở #1510 |
| Triển khai | Chưa có mã |
| Bằng chứng | [Sáu nhan đề đề xuất](#thử-nội-dung) đang chờ duyệt. Chưa có kết quả thử đọc hay thử giao diện |

## Ai làm được gì

| Việc | Admin | Moderator còn bổ nhiệm | Thành viên và khách | Bot |
| --- | --- | --- | --- | --- |
| Đọc Nét công khai | Có | Có | Có | Không áp dụng |
| Tạo và sửa | Có | Có | Không | Không |
| Duyệt và đăng | Có, tạm thời gồm cả bài tự soạn | Không | Không | Không |
| Rút | Có | Có, khi khẩn cấp và phải ghi lý do | Không | Không |
| Đăng lại bài đã rút | Có | Không | Không | Không |

## Vòng đời

| Từ | Việc | Đến | Người làm |
| --- | --- | --- | --- |
| Nháp | Gửi duyệt | Chờ duyệt | Admin, Moderator |
| Chờ duyệt | Trả sửa kèm lý do | Nháp | Admin |
| Chờ duyệt | Duyệt | Công khai | Admin |
| Công khai | Sửa rồi gửi bản mới | Bản cũ vẫn công khai, bản mới chờ duyệt | Admin, Moderator |
| Công khai | Rút | Đã rút | Admin, Moderator |
| Đã rút | Gửi lại và được duyệt | Công khai | Admin duyệt |

Ví dụ: một Nét trích sai một câu thơ lúc Admin vắng mặt. Moderator rút bài và ghi lý do. Khi có bản sửa,
Admin duyệt rồi bài mới hiện lại.

## Các mốc thử

1. **Thử nội dung, chưa viết mã.** Soạn 6 bản chữ thuộc ít nhất hai thẻ. Ghi số giờ làm từng bài. Moderator gửi
   bài cho Admin qua kênh Admin chọn.
2. **Thử cách đọc.** 8 người, 2 bài. Mỗi người đọc một bài dạng chữ và bài còn lại dạng khung, đổi cặp bài và thứ
   tự giữa các nhóm. Điều kiện làm tiếp theo [SKT-08](README.md#skt-08). Mẫu này chưa chứng minh bản khung giúp nhớ tốt hơn.
3. **Thử công khai trên Web trong 4 tuần.** Tối đa 6 Nét. Bài đi theo bản phát hành sau khi Admin duyệt. App có
   danh sách rút riêng theo [SKT-07](README.md#skt-07).
4. **Mở rộng khi đạt ngưỡng.** Lúc này mới làm màn hình soạn cho Moderator và màn hình duyệt cho Admin.

## Thử nội dung

Ở [mốc 1](https://github.com/loveoverflowcom/vink/issues/1515), bản chữ, phiếu nguồn và ghi chú duyệt
được giữ riêng. Bảng công khai chỉ ghi nhan đề, tổng giờ công và kết luận của từng bài.

| Nhan đề đề xuất | Giờ công | Kết luận |
| --- | --- | --- |
| Chiếc ghế đẩu | Chưa có số liệu | Chờ Admin duyệt |
| Canh còn nóng | Chưa có số liệu | Chờ Admin duyệt |
| Lúc dây chùng | Chưa có số liệu | Chờ Admin duyệt |
| Mười ngón tay bằng phấn | Chưa có số liệu | Chờ Admin duyệt |
| Mua hành ở đầu ngõ | Chưa có số liệu | Chờ Admin duyệt |
| Hai lần qua ngõ | Chưa có số liệu | Chờ Admin duyệt |

Chưa đủ số liệu để so trung vị với mức đề xuất 3 giờ mỗi bài. Admin chưa chọn hai bài cho mốc 2
và chưa kết luận đi tiếp, sửa cách làm hay dừng.

## Còn mở

| Câu hỏi | Người quyết | Cần trước |
| --- | --- | --- |
| Ký VDR-SKETCHES@r1 | Chủ sản phẩm | Lát mã đầu tiên |
| Ngưỡng 300 lượt mở, 50% đọc hết, 8% bấm tiếp | Chủ sản phẩm | Thử công khai |
| Nét có được dẫn tới bài của thành viên không. Cần xem lại USER-10 và ED-02 | Chủ sản phẩm | Sau bản thử |
| Nơi lưu nội dung và cách phục vụ HTML có nhan đề riêng | Kỹ thuật | Lát mã đầu tiên |

Tin tức, tab riêng, lướt vô hạn, tự chuyển khung, âm thanh và ứng dụng di động nằm ngoài bản thử.
