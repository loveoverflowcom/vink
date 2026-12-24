# LayoutSpec · Chính sách, Điều khoản và Về Vink · R3.3 (#1238)

**Intent.** Người chưa có tài khoản đọc được Vink là gì, lưu dữ liệu nào và dùng dữ liệu Google ra sao, trước khi
đăng nhập. Không cần phiên ở bất kỳ trang nào dưới đây.

**Reference.** Chủ sản phẩm duyệt giao diện ngày 22/12/2026 và chọn thêm hai trang vào Product Web (CHOICE-01 = B).
[Đặc tả R3.3, phần A–D](https://github.com/loveoverflowcom/vink/issues/1240#issuecomment-7949313193) và
[thư mục thiết kế](https://drive.google.com/drive/folders/1VzYzQQ16R02lt-J5jbqsGm-I6A8fchhh) là nguồn hình ảnh.

| Chiều | Trạng thái |
| --- | --- |
| Giao diện | Đã duyệt |
| Nội dung pháp lý | **Chưa duyệt.** Mỗi chỗ chờ hiện bằng chữ nền vàng trong ngoặc vuông |
| Triển khai | Có trong [`pages/legal.rs`](../../../apps/vink-web/src/pages/legal.rs), nằm sau `VINK_LEGAL_DRAFT`, mặc định tắt |

## Cờ bản nháp

`VINK_LEGAL_DRAFT=enabled` ở App (`VINK_SPA_LEGAL_DRAFT` khi dựng bản CSR) mở hai trang cùng mọi liên kết tới chúng.
Khi tắt, `/privacy` và `/terms` trả 404, không nơi nào dẫn tới, nhóm trong Cài đặt không hiện. Khối Về Vink ở Khám phá
vẫn còn câu giới thiệu.

Khi bật để xem thử, hai trang mang `noindex` và chưa có trong sitemap. Chỉ bỏ cờ, bỏ `noindex` và thêm vào sitemap sau khi
người có thẩm quyền điền chỗ chờ và xác nhận toàn văn, gồm các thời hạn lưu.

## Bố cục

```text
Screen #legal (/privacy, /terms)
  Link      logo 48px + "Vink" → /
  Header    h1 #legal-title, Literata 40px (hẹp 32px) · "Có hiệu lực từ …" 14px, icon đồng hồ
  Region #summary   h2 "Tóm tắt" · 4 ý
  Region × n        h2 kèm icon hoặc logo · đoạn văn hoặc bảng nhãn–giá trị (dl)
  Nav "Đi tiếp"     trang còn lại · Khám phá

Screen #explore (/)
  Region #about-vink        cuối trang, cách danh sách 40px
    Heading h2 "Về Vink" · một câu giới thiệu · hai liên kết

Screen #settings (/settings)
  Region #settings-about    sau Thông báo, trước Đăng xuất · hai hàng có mũi tên

Screen #page-account (/me), khách và người chưa đặt bút danh
  Nav #auth-legal "Thông tin pháp lý"    Điều khoản · Quyền riêng tư, dưới form
```

| Phần | Màn rộng | Dưới 760px |
| --- | --- | --- |
| Trang chính sách | Cột 768px căn giữa, đoạn văn tối đa 640px, dòng 1,7, mục cách nhau 48px | Mục cách nhau 40px |
| Tóm tắt | Lưới 2 × 2 | Danh sách dọc, hàng cách nhau 2px |
| Bảng nhãn–giá trị | Cột nhãn 152px | Nhãn nằm trên giá trị |
| Về Vink ở Khám phá | Hai nút nền nhạt cao 48px xếp ngang | Hai hàng cao tối thiểu 60px, cách nhau 2px |
| Liên kết ở `/me` | 12px màu chữ phụ, vùng bấm 48px, ngay dưới form | Neo xuống đáy, trên thanh dưới |

## Quy tắc

- Mục "Khi bạn đăng nhập bằng Google" có neo `/privacy#google`. Không hứa nút tự bỏ liên kết vì V1 chưa có.
- Hai trang không đọc phiên. Rail và thanh dưới giữ nguyên, không mục nào ở trạng thái đang chọn.
- `#about-vink` có trong HTML từ server ở mọi trạng thái danh sách, kể cả rỗng, lỗi và đang tải.
- `#about-vink` mang `data-nosnippet` vì lặp lại ở `/` và mọi trang thẻ. Đoạn trích tìm kiếm dành cho nội dung riêng của
  từng trang ([#1210](https://github.com/loveoverflowcom/vink/pull/1210)). Trình thu thập vẫn đọc được khối trong HTML.
- Dialog đăng nhập trong Reader không có liên kết pháp lý, để người đang viết nhận xét không rời bài.
- `/settings/privacy` vẫn là cài đặt quyền riêng tư của thành viên, không dẫn tới `/privacy`.
- Câu "Khi tạo tài khoản, bạn đồng ý với…" chưa hiện. Câu này cần nội dung đã duyệt và thuộc lát màn đăng ký
  ([#1240](https://github.com/loveoverflowcom/vink/issues/1240)).

## Chỗ chờ người có thẩm quyền

| Chỗ chờ | Trang |
| --- | --- |
| Tên đơn vị vận hành, email hỗ trợ, ngày hiệu lực | Cả hai |
| Nơi đặt máy chủ, phạm vi dùng Cloudflare, dịch vụ kiểm duyệt ngoài nếu đang bật | Chính sách |
| Số ngày giữ bản sao lưu, cách báo khi thay đổi lớn | Chính sách |
| Độ tuổi tối thiểu, phạm vi cho phép với tác phẩm, quy tắc cộng đồng, luật áp dụng | Điều khoản |

## Kiểm chứng

`cargo xtask verify web --scenario appearance` chạy bằng trình duyệt khách không cookie trên App thật: cờ tắt trả 404 và không có
liên kết, cờ bật trả 200, neo `#google`, điều hướng, 320 CSS px và chữ 200%. Scenario `standalone` kiểm bản CSR cùng hai
liên kết dưới form thật. Unit Web giữ số chỗ chờ của từng trang.

Bản CSR qua Pages chỉ có nội dung sau khi JavaScript chạy. Trước khi dùng `/privacy` cho consent của Google, cần kiểm lại
bằng URL thật ([#1239](https://github.com/loveoverflowcom/vink/issues/1239)).
