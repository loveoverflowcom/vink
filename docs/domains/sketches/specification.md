# Nét · đặc tả bản thử

Nét là nội dung văn học do Vink nghiên cứu, biên soạn hoặc sáng tạo, đọc theo từng khung ngắn. Yêu cầu có ID nằm ở
[trang miền](README.md). Trang này giữ định vị, quyền, vòng đời, các mốc thử và sổ quyết định. Bố cục ở
[LayoutSpec R2](layout.md). Nơi lưu, thẻ và API ở [thiết kế kỹ thuật](technical-design.md).

| Chiều | Trạng thái |
| --- | --- |
| Sản phẩm | Chủ sản phẩm duyệt [VDR-SKETCHES@r3](../../decisions/proposals/sketches/VDR-SKETCHES.r3.toml) ngày 02/01/2027, gồm cả phần A, B và C · [signoff](../../decisions/signoffs/sketches/VDR-SKETCHES.r3.toml). r3 thay [r2](../../decisions/proposals/sketches/VDR-SKETCHES.r2.toml) đã ký cùng ngày. Các điểm r3 ghi “của r2” vẫn đọc ở r2 |
| Kiến trúc | `DESIGN_PROPOSED` ở [thiết kế kỹ thuật](technical-design.md). App dùng PostgreSQL theo NET-TD-01 |
| Triển khai | App có lệnh nhập, đăng, rút, quản trị thẻ và API đọc. Web có [trang đọc liền](../../../apps/vink-web/src/pages/sketch.rs). Viết thử mở trang viết mới với đề bài từ API. Danh sách chờ #1522 |
| Bằng chứng | [Sáu nhan đề đề xuất](#thử-nội-dung) đang chờ duyệt. Bố cục đã [đo trong Preview](layout.md#mức-kiểm-chứng). Chưa có kết quả thử đọc |

## Định vị

Theo r3 phần A, chủ sản phẩm duyệt ngày 02/01/2027.

| | Văn đàn | Nét |
| --- | --- | --- |
| Ai viết | Thành viên | Đội ngũ Vink |
| Là gì | Tác phẩm | Nội dung về văn học: tác giả, tác phẩm, giải thưởng, phân tích, kỹ thuật, tiểu sử, giai thoại, dịch thuật, thi pháp, và sáng tác ngẫu hứng |
| Người đọc tới vì | Gặp một giọng viết mới | Hiểu thêm hoặc thấy lại một điều trong văn chương, trong vài phút |
| Chất lượng dựa vào | Người viết và cộng đồng | Nguồn đã kiểm, người biên tập chịu trách nhiệm, Admin duyệt |
| Vink hứa gì | Chỗ đăng và chỗ góp ý | Đúng, có nguồn, đáng đọc |

Nét là **một dòng duy nhất**. Không có tab con hay cây chuyên mục. Bài chỉ khác nhau ở thẻ, và thẻ không đổi cách dựng hay cách đọc.

| Bài ví dụ | Thẻ |
| --- | --- |
| Nghệ thuật tả cảnh ngụ tình trong Truyện Kiều | Truyện Kiều · Nguyễn Du · Phân tích · Kỹ thuật |
| Nguyễn Du và những năm tháng lưu lạc | Nguyễn Du · Tác giả · Tiểu sử |
| Nếu Nguyễn Du gặp Kafka | Nguyễn Du · Franz Kafka · Ngẫu hứng |
| Một bài thơ viết về Nguyễn Du | Nguyễn Du · Thơ · Sáng tác |
| Điều gì làm nên một tác phẩm đoạt giải Nobel? | Nobel Văn học · Giải thưởng · Phê bình |
| Cách Kafka tạo cảm giác bất an trong văn xuôi | Franz Kafka · Kỹ thuật · Phân tích |

**Bài đạt khi** người đọc kể lại được một điều cụ thể mà trước đó họ chưa biết hoặc chưa để ý, và mọi câu trích dò được về nguồn.
Bài ngẫu hứng cũng theo tiêu chí này, nhưng phải cho thấy rõ đâu là tưởng tượng.

| | Bản thử | Sau bản thử | Chưa làm |
| --- | --- | --- | --- |
| Nội dung | Tối đa 6 bài, chữ là chính, ít nhất ba hướng khác nhau | Thêm bài khi đạt ngưỡng, ảnh, loại lời mời cuối khác | Tin tức, vì cần thời hạn và quy trình đính chính |
| Thẻ | 1–4 thẻ mỗi bài, lọc từng thẻ, Admin quản trị bằng lệnh | Gộp thẻ, bí danh, ô tìm thẻ, trang riêng cho một tác giả | Kho hồ sơ tác giả, bách khoa |
| Soạn và duyệt | Gửi qua kênh Admin chọn, nhập bằng lệnh | Màn hình soạn cho Moderator, màn hình duyệt cho Admin | CMS đầy đủ |
| Cách đọc | Từng khung và đọc liền | Giọng đọc, tự chuyển khung | Lướt vô hạn, nhận xét, bài do cộng đồng hoặc bot đăng, ứng dụng di động |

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

1. **Thử nội dung, chưa viết mã.** Soạn 6 bản chữ thuộc ít nhất ba hướng nội dung theo r3 C9. Ghi số giờ làm từng bài. Moderator gửi
   bài cho Admin qua kênh Admin chọn.
2. **Thử cách đọc.** 8 người, 2 bài. Mỗi người đọc một bài dạng chữ và bài còn lại dạng khung, đổi cặp bài và thứ
   tự giữa các nhóm. Điều kiện làm tiếp theo [SKT-08](README.md#skt-08). Mẫu này chưa chứng minh bản khung giúp nhớ tốt hơn.
3. **Thử công khai trên Web trong 4 tuần.** Tối đa 6 Nét. Người vận hành nhập bản Admin đã duyệt vào
   PostgreSQL theo [NET-TD-01](technical-design.md#các-lựa-chọn). Rút bài có hiệu lực ngay theo [SKT-07](README.md#skt-07).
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
và chưa kết luận đi tiếp, sửa cách làm hay dừng. Danh sách này lập trước khi r3 được ký, nên còn phải đối chiếu với C9
ở [Còn mở](#còn-mở).

## Sổ quyết định

| Loại | Điều đã có | Nơi giữ |
| --- | --- | --- |
| Chủ sản phẩm đã ký | Tab riêng và thứ tự tab, quyền, vòng đời, tối đa 6 bài, mọi bài kết bằng Viết thử, cách lật, cách đo | r3 phần A và B |
| Chủ sản phẩm đã ký, mới ở r3 | Định vị rộng, một dòng với thẻ mở, danh mục thẻ riêng, danh sách Bài mở đầu, dòng phụ, ảnh tùy chọn, ba hướng nội dung | r3 phần A và C |
| Đề xuất kỹ thuật | PostgreSQL, bảng thẻ riêng, lọc bằng hàm thuần, không thêm service hay crate | NET-TD-01…05 |
| Đề xuất giao diện | Số đo, trạng thái, ngưỡng cử chỉ và thời lượng | [LayoutSpec R2](layout.md) |
| Chờ chủ sản phẩm | Biểu tượng Nét, ngưỡng thử công khai, người giữ danh sách thẻ khởi đầu | Bảng dưới |
| Sau bản thử | Cột “Sau bản thử” và “Chưa làm” ở [Định vị](#định-vị) | Trang này |

## Còn mở

| Câu hỏi | Người quyết | Cần trước |
| --- | --- | --- |
| Ngưỡng 300 lượt mở, 50% đọc hết, 8% bấm tiếp | Chủ sản phẩm | Thử công khai |
| Nét có được dẫn tới bài của thành viên không. Cần xem lại USER-10 và ED-02 | Chủ sản phẩm | Sau bản thử |
| Chọn lại nhan đề ở mốc 1 cho đủ ba hướng nội dung theo r3 C9. Sáu nhan đề đang đề xuất đều nghiêng về thủ pháp viết | Người soạn, Admin | Buổi thử 8 người |
| Ai giữ danh sách thẻ khởi đầu và cách viết tên riêng nước ngoài | Chủ sản phẩm | Nhập bài đầu tiên |
| Lọc trên danh sách đã tải theo NET-TD-04 | Kỹ thuật | Khi triển khai danh sách Web |

Tin tức, lướt vô hạn, tự chuyển khung, âm thanh, khối Nét trong Văn đàn và ứng dụng di động nằm ngoài bản thử.
