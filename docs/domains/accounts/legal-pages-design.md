# LayoutSpec · Chính sách, Điều khoản và Về Vink · R3.3 (#1238)

**Intent.** Người chưa có tài khoản đọc được Vink là gì, lưu dữ liệu nào và dùng dữ liệu Google ra sao, trước khi
đăng nhập. Không cần phiên ở bất kỳ trang nào dưới đây.

**Reference.** Chủ sản phẩm duyệt giao diện ngày 22/12/2026 và chọn thêm hai trang vào Product Web (CHOICE-01 = B).
[Đặc tả R3.3, phần A–D](https://github.com/loveoverflowcom/vink/issues/1240#issuecomment-7949313193) và
[thư mục thiết kế](https://drive.google.com/drive/folders/1VzYzQQ16R02lt-J5jbqsGm-I6A8fchhh) là nguồn hình ảnh.

| Chiều | Trạng thái |
| --- | --- |
| Giao diện | R3.3 đã duyệt. Ngày 28/12/2026 chủ sản phẩm duyệt [lối vào gọn](#lối-vào-gọn) thay khối Về Vink ở Khám phá và thêm lối vào trên CMP. |
| Nội dung pháp lý | **Chưa duyệt.** Ngay dưới H1 ghi “Bản nháp · Chưa có hiệu lực”. Nền vàng đánh dấu thông tin chưa xác nhận bằng lời dành cho người đọc |
| Triển khai | Có trong [`pages/legal.rs`](../../../apps/vink-web/src/pages/legal.rs), mặc định mở bản nháp trên cả App và CSR. [Lối vào gọn](#lối-vào-gọn) chưa có mã, theo dõi ở [#1406](https://github.com/loveoverflowcom/vink/issues/1406): Khám phá vẫn dùng thẻ và hai nút, CMP chưa có lối vào |

## Cờ bản nháp

Khách và thành viên đọc được cả hai bản nháp ở mọi môi trường khi không đặt cờ hoặc đặt `enabled`.
Đặt `VINK_LEGAL_DRAFT=disabled` ở App hoặc `VINK_SPA_LEGAL_DRAFT=disabled` khi dựng bản CSR để đóng ở từng nơi.
Khi tắt trên App, `/privacy` và `/terms` trả 404, không nơi nào dẫn tới, nhóm trong Cài đặt không hiện. Khối Về Vink ở Khám phá
vẫn còn câu giới thiệu. CSR bỏ liên kết và hiện trang không tìm thấy sau khi ứng dụng khởi động.

Việc mở bản nháp không phải là phê duyệt nội dung hay ghi nhận đồng ý. Hai trang mang `noindex` và chưa có trong sitemap. Chỉ bỏ cờ, bỏ `noindex` và thêm vào sitemap sau khi
người có thẩm quyền điền chỗ chờ và xác nhận toàn văn, gồm các thời hạn lưu.

## Bố cục

```text
Screen #legal (/privacy, /terms)
  Link      logo 48px + "Vink" → /
  Header    h1 #legal-title, Literata 40px (hẹp 32px) · "Bản nháp · Chưa có hiệu lực" 14px, icon đồng hồ
  Region #summary   h2 "Tóm tắt" · 4 ý
  Region × n        h2 kèm icon hoặc logo · đoạn văn hoặc bảng nhãn–giá trị (dl)
  Nav "Đi tiếp"     trang còn lại · Khám phá

Screen #explore (/, /tags/:tagId/:slug)
  Region #about-vink        cuối trang, cách danh sách 40px
    Heading h2 "Về Vink" · một câu giới thiệu · hai liên kết

Screen #settings (/settings)
  Region #settings-about    sau Thông báo, trước Đăng xuất · cùng trục icon và chữ với Giao diện, hai hàng có mũi tên

Screen #page-account (/me), khách và người chưa đặt bút danh
  Nav #auth-legal "Thông tin pháp lý"    Điều khoản · Quyền riêng tư, dưới form
```

| Phần | Màn rộng | Dưới 760px |
| --- | --- | --- |
| Trang chính sách | Cột `size.page-column` căn giữa như Khám phá (768px ở cỡ chữ mặc định), đoạn văn tối đa 640px, dòng 1,7, mục cách nhau 48px | Mục cách nhau 40px |
| Tóm tắt | Lưới 2 × 2 | Danh sách dọc, hàng cách nhau 2px |
| Bảng nhãn–giá trị | Cột nhãn 152px | Nhãn nằm trên giá trị |
| Về Vink ở Khám phá | Thẻ theo cột danh sách, hai nút nền nhạt cao 48px xếp ngang khi đủ chỗ | Hai hàng cao tối thiểu 60px, cách nhau 2px |
| Liên kết ở `/me` | Lời mời đọc bản nháp và hai link cùng nhóm dưới form, chữ phụ 12px, vùng bấm 48px | Neo xuống đáy, trên thanh dưới |

Tóm tắt, bảng thông tin và liên kết ở Khám phá chuyển sang cách xếp hẹp khi cột nội dung còn tối đa
45,5rem, kể cả khi thanh điều hướng chiếm chỗ trên máy tính bảng hoặc người đọc phóng chữ.
Khi vùng liên kết ở `/me` chỉ còn 17rem trở xuống, hai liên kết xếp dọc và bỏ dấu chấm phân cách.

## Lối vào gọn

Đích đã duyệt ngày 28/12/2026, chưa triển khai. Khi có mã, mục này thay vùng `#about-vink` trong cây vùng và dòng
“Về Vink ở Khám phá” trong bảng trên. Cài đặt và `/me` trên Web giữ nguyên. Hình ở trang Web và trang Tài khoản của
[canvas Vink Mobile](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws) (riêng tư), ảnh và bản xem trên
[Drive r2](https://drive.google.com/drive/folders/1LaDci6-XaPD411aF-PjSuPuBU6RsP3Xh). Mốc thị giác: `NO_APPROVED_REFERENCE`.

Danh sách Khám phá đã [phẳng](../discovery/work-list-design.md), nên thẻ có nền và hai nút trở thành phần nổi nhất trang.
Khối này lùi về làm chân trang.

```text
Region #about-vink — sau hàng cuối, chữ thẳng trên bg-page, ngăn bằng nét 1px outline-variant
  H2 "Về Vink" — chỉ ở ngữ nghĩa
  Row — logo 28 · câu giới thiệu
  Row — Điều khoản sử dụng · Chính sách quyền riêng tư
```

| Phần | Giá trị |
| --- | --- |
| Nền, bo góc, bóng | Không có; không còn khoảng cách 40px với danh sách |
| Đệm trên và dưới | 24 và 16; khi hai nhóm xếp dọc: 20 và 8 |
| Câu giới thiệu | `type.label` 14/400, dòng 1,5, `on-surface-variant` |
| Liên kết | `type.label` 14/500, `on-surface-variant`, vùng bấm cao từ 48, cách nhau 20; gạch chân khi trỏ; không icon, không mũi tên |
| Xếp chỗ | Một hàng tự xuống dòng: câu giới thiệu giữ ít nhất 20rem, liên kết sang phải. Thiếu chỗ thì liên kết xuống dưới, thẳng mép trái. Không cắt chữ |

Khi tắt cờ bản nháp, khối còn logo và câu giới thiệu. `data-nosnippet`, HTML từ server và tiêu đề H2 giữ nguyên.

Trên CMP:

- **Cài đặt:** nhóm hai hàng “Điều khoản sử dụng” và “Chính sách quyền riêng tư”, sau Chế độ màu, trước Đăng xuất. Nhóm có nhãn đọc
  “Về Vink”, không có tiêu đề nhìn thấy. Cả hai dùng icon `description-outline` để không lẫn với khiên của “Quyền riêng tư”;
  cuối hàng là `open-in-new`, nhãn đọc thêm “mở trang Web”.
- **Đăng nhập:** một dòng “Điều khoản · Quyền riêng tư” 12sp, `on-surface-variant`, vùng chạm 48, sát đáy trên thanh dưới. Chữ lớn thì
  cuộn cùng biểu mẫu, không đè lên nút; khi không đủ một hàng, hai liên kết xếp dọc và bỏ dấu chấm.
- **Khám phá:** không có khối Về Vink.
- Cả hai nơi mở `/terms` và `/privacy` bằng trình duyệt. Trang Web tự ghi trạng thái bản nháp. Bảng đăng nhập mở từ Đọc không có hai liên kết này,
  như dialog của Reader Web.

## Quy tắc

- Mục "Khi bạn đăng nhập bằng Google" có neo `/privacy#google`. Không hứa nút tự bỏ liên kết vì V1 chưa có.
- Hai trang không đọc phiên. Rail và thanh dưới giữ nguyên, không mục nào ở trạng thái đang chọn.
- `#about-vink` có trong HTML từ server ở mọi trạng thái danh sách, kể cả rỗng, lỗi và đang tải.
- `#about-vink` mang `data-nosnippet` vì lặp lại ở `/` và mọi trang thẻ. Đoạn trích tìm kiếm dành cho nội dung riêng của
  từng trang ([#1210](https://github.com/loveoverflowcom/vink/pull/1210)). Trình thu thập vẫn đọc được khối trong HTML.
- Dialog đăng nhập trong Reader không có liên kết pháp lý, để người đang viết nhận xét không rời bài.
- `/settings/privacy` vẫn là cài đặt quyền riêng tư của thành viên, không dẫn tới `/privacy`.
- Lối vào dưới form chỉ mời đọc bản nháp. Không coi đăng ký là đồng ý với văn bản chưa có hiệu lực.
- [USER-01@r3](../../decisions/proposals/audience-age/USER-01.r3.toml) quy định người tạo tài khoản thành viên tự
  xác nhận đủ 16 tuổi, kể cả qua Google. Đọc công khai không hỏi tuổi. Nội dung bản nháp không triển khai
  bước xác nhận khi đăng ký. Vẫn hoãn thu thập ngày sinh.

## Chỗ chờ người có thẩm quyền

| Chỗ chờ | Trang |
| --- | --- |
| Tên đơn vị vận hành, email hỗ trợ, ngày hiệu lực | Cả hai |
| Nơi đặt máy chủ, phạm vi dùng Cloudflare, dịch vụ kiểm duyệt ngoài nếu đang bật | Chính sách |
| Số ngày giữ bản sao lưu, cách báo khi thay đổi lớn | Chính sách |
| Phạm vi cho phép với tác phẩm, quy tắc cộng đồng, luật áp dụng | Điều khoản |

## Kiểm chứng

Lối vào gọn mới ở mức thiết kế: CSS thử đã nạp lên Khám phá của App cục bộ (bản dựng trước #1404, dữ liệu mẫu, Chromium) ở 320, 390, 768
và 1440px, sáng, tối, chữ tới 200%, không tràn và không đè chữ. Mã Web, CMP, máy thật và trình đọc màn hình là **NOT_RUN**.

`cargo xtask verify web --scenario appearance` chạy bằng trình duyệt khách không cookie trên App thật: hai trang mặc định trả 200,
tắt cờ trả 404 và ẩn liên kết. Các ca kiểm bao gồm neo `#google`, trang thẻ, điều hướng, 320 CSS px và chữ 200%. Scenario `standalone` kiểm bản CSR cùng hai
liên kết dưới form thật. Unit Web kiểm nhãn bản nháp và nội dung chờ xác nhận.

Bản CSR qua Pages chỉ có nội dung sau khi JavaScript chạy. Trước khi dùng `/privacy` cho consent của Google, cần kiểm lại
bằng URL thật ([#1239](https://github.com/loveoverflowcom/vink/issues/1239)).
