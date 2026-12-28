# Đối chiếu giao diện Web và Compose Multiplatform

Phạm vi là thư viện và mẫu đang có trong [build CMP](../../packages/ui-system/cmp/README.md).
Ứng dụng Web và mẫu Compose khác dữ liệu và quyền. Mẫu không đăng nhập, truy vấn,
gửi nhận xét, lưu hay công khai bài. [Danh mục](../../packages/ui-system/shared/preview-catalog.json)
giữ từng trạng thái và mức hỗ trợ. [Bản đồ API](../../packages/ui-system/shared/api-coverage.json)
ghi component và file nguồn. Không có ảnh chuẩn hồi quy đã duyệt cho CMP.

## Ma trận theo tác vụ

| Web hiện hành | Mẫu CMP | Điểm cần khớp và giới hạn |
| --- | --- | --- |
| [Khám phá](../../apps/vink-web/src/pages/discovery.rs) | `screen.explore` | Hàng phẳng theo [LayoutSpec chung](../domains/discovery/work-list-design.md). Cả hàng mở bài, tên tác giả mở hồ sơ. Dạng bài, ngày hoặc số liệu chưa có dữ kiện thì bỏ. Tìm và lọc thẻ nằm trong một màn riêng. |
| [Đọc](../../apps/vink-web/src/pages/mod.rs) | `screen.reader` | Quay lại, nhan đề, người viết, ngày và nhãn bản công khai, văn bản. Giữ dòng và khổ. Lỗi đọc có nút thử lại tại chỗ. Mẫu không có lịch sử trình duyệt. |
| [Nhận xét](../../apps/vink-web/src/pages/discussion.rs) | `composition.feedback`, `screen.reader/feedback` | Một vùng cho cả cuộc trò chuyện. Phản hồi thẳng hàng ở tầng hai. Giữ chữ đang nhập khi bị chặn hoặc chưa rõ kết quả. |
| [Bàn viết](../../apps/vink-web/src/pages/desk/works.rs) | `screen.desk` | Một hàng cho mỗi bài, mở bằng nhan đề. Không lặp lại bài gần nhất. Phiên bản và thời gian lấy từ mẫu, không suy trạng thái công khai. |
| [Soạn bài](../../apps/vink-web/src/pages/desk.rs) | `screen.editor` | Nhóm hành động tự xuống dòng rồi đến mặt viết. Một trường giữ lựa chọn và bộ gõ, dòng `#` đầu là nhan đề. Lưu và gửi duyệt chốt chữ đang ghép rồi chỉ phát ý định; không có Xem trước hay CodeMirror. |
| [Tài khoản](../domains/accounts/account-profile-design.md) | `screen.me` | Tách danh tính và giao diện. Chọn màu chỉ trong mẫu. Không giả phiên hay lưu tùy chọn thành viên. |
| [Shell](../../apps/vink-web/src/shell.rs) | `navigation.*` | Giữ thứ tự đích, nền trang liền với điều hướng, icon nét. Thanh dưới và rail hẹp đặt nhãn bên dưới vùng chọn. Mẫu lớp phủ riêng kiểm đóng và trả focus. |
| [Thành phần](../../packages/ui-system/shared/components.md) | `foundation.*`, `text.*`, `layout.*`, `identity.*` | Dùng role của token, giữ phân biệt nhan đề văn học và tên trang. Avatar, ảnh và glyph theo registry chung. |
| [Nhập và phản hồi](state-and-feedback.md) | `action.*`, `field.*`, `state.*`, `composition.nested`, `composition.interaction` | Trạng thái có chữ, focus nhìn được, nhãn không phụ thuộc placeholder. Giữ mô hình trạng thái, vùng chạm và giảm chuyển động của Compose. |
| [Thấm](reader-and-discussion-actions.md), [chọn thẻ](../domains/discovery/tag-selection-design.md) | `composition.endorsement`, `composition.tag-selector` | Giữ icon và trạng thái xác nhận từ owner. Không thay đổi quyền ghi hay tự chọn khi đang gõ dấu. |

Menu, hàng tab, link dáng nút, hộp xác nhận, mã xác minh, cặp Lưu và Thấm, thông báo và mẫu khám phá theo uy tín
chỉ có phía Leptos trong catalog. Các route khác ở [router](../../apps/vink-web/src/lib.rs)
không có màn tương ứng trong CMP. Không ghép các mẫu thành router sản phẩm.

## LayoutSpec theo vùng

```text
Screen #sample
  Column #page — căn giữa theo chiều rộng còn lại
    Region #context — tiêu đề trang hoặc đường về
    Region #controls — tìm kiếm hoặc thanh hành động nếu có
    Region #content — hàng bài, mặt đọc, mặt viết hoặc thông tin tài khoản
    Region #feedback — khi có thảo luận, sau bài đọc
    Region #result — kết quả thao tác cục bộ
```

Hai theme dùng cùng cấu trúc. Nền trang và điều hướng dùng bg-page và bg-nav.
Khám phá và Bàn viết dùng tên trang 24 sp với mặt chữ UI. Hàng bài nằm thẳng trên nền trang,
ngăn bằng nét mảnh. Màu primary-container dành cho bản nháp gần đây. Ô tìm chỉ có gạch chân,
nhóm lệnh dùng nền cao hơn.
Chữ trên giấy giữ Literata. Ba lựa chọn giao diện nối liền, cách nhau 2 dp,
có dấu kiểm và ngữ nghĩa chọn một. Mẫu Tài khoản dùng dữ liệu khách giả lập. Cột trang và chữ đọc tối đa
672 dp. Không kéo dài câu để lấp màn rộng. [Khung](../../packages/ui-system/shared/navigation.md)
dùng thanh dưới khi dưới 600 dp, rail từ 600 dp và mặc định mở rộng từ 840 dp
theo ngữ cảnh và lựa chọn người dùng. Host chẩn đoán giữ cuộn, vùng an toàn
và bàn phím. Khám phá, Bàn viết và Tài khoản đổi mẫu bằng thanh điều hướng.
Mở “Vink · Mẫu” để xem kịch bản và thông tin kỹ thuật. Điều hướng trong thẻ,
xem trước, lưu và gửi vẫn chỉ ghi nhận ý định trong mẫu.

Khi hẹp hoặc chữ 200%, ưu tiên nhãn đủ, hành động xuống dòng và cuộn dọc.
Không thay instance trường nhập khi đổi khung. Nhấn hoặc Enter chỉ phát một
ý định. Khi thử đọc lại, giữ focus ở nút chờ, chỉ chuyển tới tiêu đề khi người
đọc vẫn ở đó. Đóng overlay theo [quy tắc tương tác](interaction-foundation.md).
Kiểm riêng số đo, font thực, thứ tự focus và replay bộ gõ. Ảnh JVM không thay
cho tương tác trên máy hay kiểm bằng trình đọc màn hình.
