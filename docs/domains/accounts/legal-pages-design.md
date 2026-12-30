# LayoutSpec · Chính sách, Điều khoản và Về Vink · R3.3 (#1238)

**Intent.** Người chưa có tài khoản đọc được Vink là gì, lưu dữ liệu nào và dùng dữ liệu Google ra sao, trước khi
đăng nhập. Không cần phiên ở bất kỳ trang nào dưới đây.

**Reference.** Chủ sản phẩm duyệt giao diện ngày 22/12/2026 và chọn thêm hai trang vào Product Web (CHOICE-01 = B).
[Đặc tả R3.3, phần A–D](https://github.com/loveoverflowcom/vink/issues/1240#issuecomment-7949313193) và
[thư mục thiết kế](https://drive.google.com/drive/folders/1VzYzQQ16R02lt-J5jbqsGm-I6A8fchhh) là nguồn hình ảnh.

| Chiều | Trạng thái |
| --- | --- |
| Giao diện | R3.3 đã duyệt. Ngày 28/12/2026 chủ sản phẩm duyệt [lối vào gọn](#lối-vào-gọn) thay khối Về Vink ở Khám phá và thêm lối vào trên CMP, rồi duyệt [hai lối vào của Tài khoản](#lối-vào-trong-tài-khoản) theo [R5](personal-library.md). |
| Nội dung pháp lý | Chủ sản phẩm đã ký toàn văn hai bản r1 ngày 30/12/2026. Chưa công bố bản chính thức. Ngay dưới H1 ghi “Bản nháp · Chưa có hiệu lực”. |
| Triển khai | Có trong [`pages/legal.rs`](../../../apps/vink-web/src/pages/legal.rs), mặc định mở bản nháp trên cả App và CSR. [Lối vào gọn](#lối-vào-gọn) có ở cuối Khám phá, trang thẻ và [mẫu Tài khoản CMP](../../../packages/ui-system/cmp/diagnostics/src/commonMain/kotlin/vink/ui/preview/AccountSample.kt) ([#1406](https://github.com/loveoverflowcom/vink/issues/1406)). |

## Cờ bản nháp

Khách và thành viên đọc được cả hai bản nháp ở mọi môi trường khi không đặt cờ hoặc đặt `enabled`.
Đặt `VINK_LEGAL_DRAFT=disabled` ở App hoặc `VINK_SPA_LEGAL_DRAFT=disabled` khi dựng bản CSR để đóng ở từng nơi.
Khi tắt trên App, `/privacy` và `/terms` trả 404, không nơi nào dẫn tới, nhóm trong Cài đặt không hiện. Khối Về Vink ở Khám phá
vẫn còn câu giới thiệu. CSR bỏ liên kết và hiện trang không tìm thấy sau khi ứng dụng khởi động.

Việc mở bản nháp không phải là phê duyệt nội dung hay ghi nhận đồng ý. Hai trang mang `noindex` và chưa có trong sitemap. Chỉ bỏ cờ, bỏ `noindex` và thêm vào sitemap sau khi
đã ký toàn văn, kiểm tra điều kiện phát hành và ghi ngày công bố bản chính thức.

## Bố cục

```text
Screen #legal (/privacy, /terms)
  Link      logo 48px + "Vink" → /
  Header    h1 #legal-title, Literata 40px (hẹp 32px) · "Bản nháp · Chưa có hiệu lực" 14px, icon đồng hồ
  Region #summary   h2 "Tóm tắt" · 4 ý
  Region × n        h2 kèm icon hoặc logo · đoạn văn hoặc bảng nhãn–giá trị (dl)
  Nav "Đi tiếp"     trang còn lại · Khám phá

Screen #explore (/, /tags/:tagId/:slug)
  Region #about-vink        sau danh sách, ngăn bằng nét mảnh
    Heading h2 "Về Vink" chỉ ở ngữ nghĩa · logo và câu giới thiệu · hai liên kết khi mở bản nháp

Screen #settings (/settings)
  Region #settings-about    sau Thông báo, trước Đăng xuất · hai hàng có mũi tên, h2 "Về Vink" chỉ ở ngữ nghĩa

Screen #page-account (/me), khách và người chưa đặt bút danh
  Nav #auth-legal "Thông tin pháp lý"    Điều khoản sử dụng, Chính sách quyền riêng tư, dưới form
```

| Phần | Màn rộng | Dưới 760px |
| --- | --- | --- |
| Trang chính sách | Cột `size.page-column` căn giữa như Khám phá (768px ở cỡ chữ mặc định), đoạn văn tối đa 640px, dòng 1,7, mục cách nhau 48px | Mục cách nhau 40px |
| Tóm tắt | Lưới 2 × 2 | Danh sách dọc, hàng cách nhau 2px |
| Bảng nhãn–giá trị | Cột nhãn 152px | Nhãn nằm trên giá trị |
| Về Vink ở Khám phá | [Chân trang phẳng](#lối-vào-gọn), liên kết bên phải nếu đủ chỗ | Liên kết xuống dưới theo bề rộng thực của cột |
| Liên kết ở `/me` | [Hai liên kết gạch chân](#lối-vào-trong-tài-khoản) dưới form | Neo xuống đáy, trên thanh dưới |

Bốn ý tóm tắt nằm trong một khối bo góc, cách nhau 2px theo cả hai chiều.
Biểu tượng ở tiêu đề mục và tóm tắt dùng màu `primary` của Vink. Trên màn rộng,
đoạn văn thẳng với chữ của tiêu đề mục, biểu tượng nằm bên trái.
Khi cột nội dung còn tối đa 45,5rem, đoạn văn dùng hết chiều ngang, tóm tắt và bảng
thông tin xếp dọc, kể cả khi thanh điều hướng chiếm chỗ hoặc người đọc phóng chữ.
Khi vùng liên kết ở `/me` chỉ còn 17rem trở xuống, hai liên kết xếp dọc.

## Lối vào trong Tài khoản

Đã duyệt ngày 28/12/2026 trên [canvas Cá nhân R5](https://claude.ai/artifact/BCyE3oHwhTNihTxSwXNewH) (riêng tư).
Bản trước không gạch chân nên hai nhãn dưới form trông như chữ thường. Hai lối vào và chân Khám phá nay dùng
cùng tên đầy đủ của trang đích.

- **Dưới form `/me`:** chữ 13px, `on-surface-variant`, luôn gạch chân nét 1px cách chữ 3px. Vùng bấm cao từ 48px,
  hai liên kết cách nhau 20px, căn giữa và xuống dòng khi thiếu chỗ. Không còn câu “Đọc trước bản nháp”
  và dấu chấm: trạng thái bản nháp nằm ngay dưới H1 của trang đích.
- **Cài đặt:** hai hàng cùng khuôn với [các hàng khác](personal-library.md#cài-đặt), cả hai dùng `description-outline`
  để không lẫn với khiên của “Quyền riêng tư”.

## Lối vào gọn

Đã duyệt ngày 28/12/2026. Hình ở trang Web và trang Tài khoản của
[canvas Vink Mobile](https://claude.ai/artifact/5ehg8ZUUW4qri5wq1CC5ws) (riêng tư), ảnh và bản xem trên
[Drive r2](https://drive.google.com/drive/folders/1LaDci6-XaPD411aF-PjSuPuBU6RsP3Xh). Mốc thị giác: `NO_APPROVED_REFERENCE`.

Chân trang dùng cùng nền với [danh sách Khám phá](../discovery/work-list-design.md). Xem ảnh
[Web](https://drive.google.com/file/d/1zBrfxyca41dowNaZ4LnOmQndwRafTCps/view) và
[CMP](https://drive.google.com/file/d/1wtuo6cy4Zzh8ptZCa5LnQ9rfGW3sYLKN/view).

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

Dưới 44rem chiều rộng cột, giảm đệm và căn logo theo dòng đầu. Khi tắt cờ bản nháp, khối còn logo và câu giới thiệu. `data-nosnippet`, HTML từ server và tiêu đề H2 giữ nguyên.

Trên CMP:

- **Cài đặt:** nhóm hai hàng “Điều khoản sử dụng” và “Chính sách quyền riêng tư”, sau Chế độ màu, trước Đăng xuất. Nhóm có nhãn đọc
  “Về Vink”, không có tiêu đề nhìn thấy. Cả hai dùng icon `description-outline` để không lẫn với khiên của “Quyền riêng tư”;
  cuối hàng là `open-in-new`, nhãn đọc thêm “mở trang Web”. Hàng cao ít nhất 56dp, cách nhau 2dp, góc ngoài 20dp, góc trong 4dp.
- **Đăng nhập:** một dòng “Điều khoản · Quyền riêng tư” 12sp, `on-surface-variant`, vùng chạm 48, sát đáy trên thanh dưới. Chữ lớn thì
  cuộn cùng biểu mẫu, không đè lên nút; khi không đủ một hàng, hai liên kết xếp dọc và bỏ dấu chấm.
- **Khám phá:** không có khối Về Vink.
- Mỗi lần bấm gửi một yêu cầu `openWeb` cho host với đường dẫn `/terms` hoặc `/privacy`. Preview ghi nhận đích trong nhật ký mẫu,
  không gửi dữ liệu nhập hay ngữ cảnh đọc. App thật sẽ xử lý việc mở trình duyệt. Trang Web tự ghi trạng thái bản nháp.
  Bảng đăng nhập mở từ Đọc không có hai liên kết này.

## Quy tắc

- Mục "Khi bạn đăng nhập bằng Google" có neo `/privacy#google`. Không hứa nút tự bỏ liên kết vì V1 chưa có.
- Hai trang không đọc phiên. Rail và thanh dưới giữ nguyên, không mục nào ở trạng thái đang chọn.
- `#about-vink` có trong HTML từ server ở mọi trạng thái danh sách, kể cả rỗng, lỗi và đang tải.
- `#about-vink` mang `data-nosnippet` vì lặp lại ở `/` và mọi trang thẻ. Đoạn trích tìm kiếm dành cho nội dung riêng của
  từng trang ([#1210](https://github.com/loveoverflowcom/vink/pull/1210)). Trình thu thập vẫn đọc được khối trong HTML.
- Dialog đăng nhập trong Reader không có liên kết pháp lý, để người đang viết nhận xét không rời bài.
- `/settings/privacy` vẫn là cài đặt quyền riêng tư của thành viên, không dẫn tới `/privacy`.
- Lối vào dưới form chỉ dẫn tới bản nháp. Không coi đăng ký là đồng ý với văn bản chưa có hiệu lực.
- [USER-01@r3](../../decisions/proposals/audience-age/USER-01.r3.toml) quy định người tạo tài khoản thành viên tự
  xác nhận đủ 16 tuổi, kể cả qua Google. Đọc công khai không hỏi tuổi. Nội dung bản nháp không triển khai
  bước xác nhận khi đăng ký. Vẫn hoãn thu thập ngày sinh.

## Toàn văn và điều kiện công bố

<!-- vdr: active VDR-PRIVACY-POLICY@r1 -->
<!-- vdr: active VDR-TERMS-OF-USE@r1 -->

| Trang | Toàn văn và chữ ký | Phạm vi |
| --- | --- | --- |
| /privacy | [VDR-PRIVACY-POLICY@r1](../../decisions/proposals/account/VDR-PRIVACY-POLICY.r1.toml) · [Đã ký](../../decisions/signoffs/account/VDR-PRIVACY-POLICY.r1.toml) | Dữ liệu tài khoản, Google, cookie, bên xử lý, quyền của người dùng, thời hạn lưu và xóa |
| /terms | [VDR-TERMS-OF-USE@r1](../../decisions/proposals/account/VDR-TERMS-OF-USE.r1.toml) · [Đã ký](../../decisions/signoffs/account/VDR-TERMS-OF-USE.r1.toml) | Độ tuổi, quyền tác giả, quy tắc cộng đồng, kiểm duyệt, Bot và giải quyết tranh chấp |

Chủ sản phẩm xác nhận ngày 30/12/2026 trong phiên Codex về #1238 rằng máy chủ ở Việt Nam,
hiện không chuyển nội dung cho bên ngoài kiểm duyệt và dùng địa chỉ hỗ trợ `vink.forum@gmail.com`.
Phạm vi đã duyệt trước khi trình ký gồm các mốc lưu trữ, thông báo trước 7 ngày khi thay đổi lớn,
quyền sử dụng tác phẩm, quy tắc cộng đồng, luật áp dụng và đoạn về Bot. Mỗi trang có một quyết định
riêng cho toàn văn. Mục `resolution` bao gồm cả tiêu đề, tóm tắt và các mục nội dung.

### Kiểm tra trước khi công bố

Các bước dưới đây còn cần bằng chứng vận hành. Hai mốc 30 ngày và 7 ngày là cam kết trong bản r1.

- **Bản sao dự phòng.** [Tác vụ hằng ngày](../../../infra/production/backup.sh) chỉ dọn theo số lượng
  sau lần sao lưu thành công. Giữ tối đa bảy bộ và dọn theo tuổi độc lập với việc tạo bộ mới.
  Kiểm kê cả [bản sao khi bảo trì và cơ sở dữ liệu dùng để quay lui](../../../infra/cloudflare/production/maintenance.py),
  tệp dở dang và bản sao ngoài máy chủ nếu có. Tính hạn từ khi tạo, đặt lịch dọn có khoảng dự phòng,
  cảnh báo trước hạn khi không dọn được và xử lý bản đang cần để phục hồi trước khi hết hạn.
  Trên môi trường cô lập, thử khi chỉ còn một bộ, khi sao lưu lỗi kéo dài và khi hết hạn giữa hai lần chạy.
  Xác nhận không còn bản quá 30 ngày và [khôi phục không làm sống lại dữ liệu đã xóa](account-deletion.md).
- **Thông báo thay đổi lớn.** Diễn tập một lần thay đổi với bản đang áp dụng và bản sắp áp dụng.
  Đăng trên Vink hoặc gửi email, nêu phần thay đổi và ngày áp dụng. Lưu nội dung, phiên bản, kênh và
  thời điểm thông báo thực tế. Nếu chưa đủ 7 ngày thì lùi ngày áp dụng. Theo câu chữ r1, mốc này áp dụng
  cho thay đổi lớn sau khi công bố, không tạo thời gian chờ cho lần công bố đầu tiên.
- **Bên kiểm soát dữ liệu.** Xác nhận tên cá nhân hoặc tổ chức quyết định mục đích và phương tiện xử lý,
  vai trò thực tế, kênh hỗ trợ và bên nhận dữ liệu. Với từng mục đích cần xin đồng ý, kiểm tra người dùng
  biết bên chịu trách nhiệm, loại dữ liệu, mục đích, quyền và nghĩa vụ trước khi chọn. Kiểm tra cả trường hợp
  từ chối và rút lại, không chọn sẵn. Phải tra lại được ai đã đồng ý, lúc nào và với nội dung nào.
  Đối chiếu [Điều 2 và 9 Luật 91/2025/QH15](https://congbao.chinhphu.vn/van-ban/luat-so-91-2025-qh15-45578.htm)
  và [Điều 6 Nghị định 356/2025/NĐ-CP](https://congbao.chinhphu.vn/van-ban/nghi-dinh-so-356-2025-nd-cp-468371.htm).
- **Yêu cầu của người dùng.** Thử tiếp nhận và xử lý yêu cầu tại hộp thư hỗ trợ. Phân biệt hạn
  [dọn tài khoản](account-deletion.md) từ lúc chấp nhận, tuổi mỗi bản sao và thời hạn xử lý yêu cầu xóa
  dữ liệu hợp lệ theo khoản 4 Điều 5 của Nghị định trên. Rà soát pháp lý các trường hợp có bên xử lý khác
  hoặc cần gia hạn. Kiểm chứng bước tự xác nhận đủ 16 tuổi khi tạo tài khoản bằng email và Google.

Khi phát hành, ghi ngày công bố cụ thể thay nhãn bản nháp và kiểm hai URL bằng phiên khách.
Nếu sửa toàn văn, tạo revision mới và ký đúng SHA, giữ nguyên bản đã ký. Việc ký toàn văn không tự
bật Google, cấp quyền vận hành bot hoặc cấp quyền sử dụng riêng đối với bất kỳ tác phẩm nào.

## Kiểm chứng

`cargo xtask verify web --scenario appearance` chạy bằng trình duyệt khách không cookie trên App thật: hai trang mặc định trả 200,
tắt cờ trả 404 và ẩn liên kết. Các ca kiểm bao gồm neo `#google`, trang thẻ, điều hướng, 320 CSS px và chữ 200%. Scenario `standalone` kiểm bản CSR cùng hai
liên kết dưới form thật. Unit Web kiểm nhãn bản nháp, email hỗ trợ và đối chiếu toàn văn với từng quyết định.

Bản CSR qua Pages chỉ có nội dung sau khi JavaScript chạy. Trước khi dùng `/privacy` cho consent của Google, cần kiểm lại
bằng URL thật ([#1239](https://github.com/loveoverflowcom/vink/issues/1239)).

Đối với [#1406](https://github.com/loveoverflowcom/vink/issues/1406), [kiểm thử Web](../../../apps/vink-web/e2e/legal-smoke.mjs)
đo chân trang trên Khám phá và trang thẻ cho khách và thành viên ở 320, 390, 768 và 1440px, hai chế độ màu, chữ 100%, 150% và 200%.
Kiểm thêm cây trợ năng, focus bàn phím và việc bỏ vùng liên kết khi tắt bản nháp.

Trên CMP Desktop, [kiểm thử tương tác](../../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview/LegalLinksTest.kt)
kiểm đích, số yêu cầu, dữ liệu nhập và chế độ màu. [Kiểm thử bố cục](../../../apps/vink-preview/cmp/src/desktopTest/kotlin/vink/ui/preview/LegalCaptureTest.kt)
dùng 320 và 390dp, chữ 100% và 200%, sáng và tối, cả khi đăng nhập báo lỗi.
Thu hẹp chiều cao chỉ mô phỏng vùng còn lại của biểu mẫu. Bàn phím hệ điều hành, TalkBack và VoiceOver chưa được kiểm trên máy thật.
