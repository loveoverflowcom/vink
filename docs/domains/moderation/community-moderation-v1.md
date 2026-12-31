# Kiểm duyệt cộng đồng và Vink Admin V1

Chủ sản phẩm chốt Q01–Q14 và các mục I–XII ngày 02/12/2026 trong [#747](https://github.com/loveoverflowcom/vink/issues/747). Trang này ghi hành vi đích và phép kiểm cho từng lát. [#781](https://github.com/loveoverflowcom/vink/issues/781) sở hữu phần tài liệu. [Kho quyết định](README.md#quyết-định-theo-revision) ghi hiệu lực revision. [Sổ triển khai](implementation.md) ghi code và bằng chứng runtime.

## Truy vết quyết định

| Nguồn #747 | Owner và thay đổi | Nghiệm thu #781 / #747 |
| --- | --- | --- |
| Q01 A | [Staff Session](../accounts/staff-session.md) và [Web boundary](../../engineering/web-preview-boundary.md). Vink Admin tại `admin.vink.forum`, app đích `apps/vink-admin-web`. | 05 / 06 |
| Q02 A | MOD-11, [cửa Product/Staff](staff-router.md). Moderator làm việc tại `vink.forum` với capability theo target. | 02 / 04, 06 |
| Q03 A | MOD-11, ADM-01. Một preset toàn Vink cấp Works và Comments. | 02 / 02 |
| Q04 | ADM-01, MOD-11/12. ADM-01@r3 thay phạm vi grant cũ ngày 04/12/2026. Giữ căn cứ đã ghi cho audit. | 02 / 02 |
| Q05 A | [Staff Session](../accounts/staff-session.md), MOD-11. Moderator giữ Product Session, xét lại quyền tại commit. | 02 / 02, 06 |
| Q06 | MOD-06/07/08, USER-05. Works AI/Human/Hybrid, ưu tiên Hybrid khi AI thật đạt qualification. Comments thủ công/hậu kiểm. | 03 / 03 |
| Q07 A | MOD-03/08/14. Lỗi hoặc hết retry để ca chờ người, giữ bản đang công khai. | 03 / 03 |
| Q08 B | MOD-02/12. Dùng ReviewCase, nhận/trả/tiếp quản và CAS theo version. | 03 / 02, 03 |
| Q09 B | MOD-10, ADM-04, O-15. Admin kết luận cuối. Moderator chỉ phân loại nếu policy cho phép. | 01, 03 / 05 |
| Q10 A | MOD-13/15, ADM-03, PUB-08. Thu hồi bản công khai hoặc ẩn/khôi phục nhận xét đúng target/version và quyền tác giả. | 02, 03 / 07 |
| Q11 B | MOD-11/13 và mục Báo cáo nội dung. PR V1 riêng sau lõi Moderator. | 03 / 05, 12 |
| Q12 | MOD-04/10/15 và mục Lịch sử. Tác giả biết nguồn, lý do và lời nhắn; từ 26/12/2026 thấy thêm bút danh Moderator ở quyết định tác phẩm. Admin tra danh tính nội bộ theo ca. | 04 / 10, 11 |
| Q13 B | [Staff Session](../accounts/staff-session.md). Thành viên · Kiểm duyệt & AI · Phản hồi · Hệ thống (gồm Nhật ký). | 05 / 06 |
| Q14 A | [Staff Session](../accounts/staff-session.md#7-gate-trước-production-q14). Cloudflare Access, phiên Staff ngắn hơn, MFA, xác thực lại thao tác nhạy cảm. | 05 / 06, 13 |
| III–IV, XI | MOD-11/13/15, quyền tác giả và các mục Quyền, Giao diện. Huy hiệu theo vai trò hiện hành. Tự né, xác nhận, lý do, chống lạm dụng và audit. | 02, 04 / 02, 04, 07, 10 |
| V | [Staff Session](../accounts/staff-session.md#7-gate-trước-production-q14). Cho thu hồi ghế cuối. Đề xuất diễn tập recovery CLI độc lập. | 05 / 13 |
| VI | MOD-07/15 và mục Lịch sử. Admin tra theo nội dung/ca. Giữ lịch sử theo privacy/retention. | 04 / 11 |
| VII–IX | MOD-06/08/10/12/14. Giữ ngoại lệ mock #536, #182 độc lập, User Report sau lõi, phân biệt phản đối và sửa sai. | 01, 03 / 03, 05, 12 |
| X, XII | [Web boundary](../../engineering/web-preview-boundary.md), mục Phép đo và bảng revision trong registry. Đo trước/sau, giữ lựa chọn đóng gói cho lát thực thi. | 01, 05, 06 / 01, 08, 09 |

## Quyền theo phiên và đối tượng

| Actor | Phiên / nguồn quyền | Thao tác và đối tượng |
| --- | --- | --- |
| Member / tác giả | Product, standing và quyền sở hữu | Đọc phần công khai, sửa/xóa tác phẩm của mình, quyết định audience và gửi đúng revision. Tác giả phản đối quyết định đủ điều kiện của mình. Member báo tác phẩm/nhận xét sau lát User Report. |
| Moderator | Product, bổ nhiệm toàn Vink còn hiệu lực | Nhận/trả ca, duyệt/từ chối revision Works đã gửi, ghi đè evaluator, thu hồi xuất bản trên con trỏ đang công khai theo policy. Với Comments, xử lý hàng chờ, ẩn/khôi phục đúng phiên bản. Trong lát User Report, xem/xử lý báo cáo nội dung theo quyền trên target. Có thể phân loại phản đối nếu policy cho phép. |
| Người giữ ghế Admin, không có preset | Product | Ghế không cấp quyền nào trên Product. Quyền Member/tác giả như trên. |
| Người giữ ghế Admin, có preset | Product | Cùng quyền, tự né và giới hạn của Moderator đối với Works + Comments. Không dùng ghế để tiếp quản hoặc kết luận phản đối. |
| Admin có quyền | Staff, ghế hiện hành và standing | Quản lý grants/groups, tiếp quản ca có lý do, xử lý theo capability Staff và đúng revision, kết luận phản đối, dừng tự động, tra audit và danh tính theo ca, tiếp nhận phản hồi ngoài phạm vi nội dung. |
| Evaluator | Danh tính dịch vụ, job còn mở | Nhận đúng snapshot Works tác giả gửi và nộp kết quả gắn phiên bản. App quyết định áp dụng dưới policy, binding và fences hiện hành. |

<!-- vdr: active ADM-01@r3 -->

Mạnh chốt OP-04 ngày 04/12/2026. Một bổ nhiệm gắn với một thành viên, áp dụng đồng thời
cho Works và Comments trên toàn Vink. Có thể bổ nhiệm nhiều người, chọn hạn hoặc vô hạn,
gia hạn, thu hồi. Lần đọc kế tiếp xét lại standing và thời hạn trước khi trả quyền, huy hiệu và ETag.
Các grant theo nhóm, tác phẩm, một miền hoặc kế thừa vẫn lưu lịch sử. Kể cả khi kết hợp,
chúng không cấp quyền V1. Mỗi quyết định giữ reviewer và căn cứ cho Staff tra cứu. Khi hai Moderator cùng xem một ca, Product chỉ trả danh tính người nhận và ghi chú của chính người xem. Staff được tra đầy đủ.

Khi ghi, App kiểm
lại các điều kiện dưới khóa của owner và so phiên bản ca/quyết định trước commit. Tự né nội dung
của mình và nhận xét trên bài của mình, cùng các xung đột policy cấm. Thao tác nhạy cảm có xác
nhận, lý do theo policy, giới hạn tần suất và audit. Moderator V1 dùng luồng xác thực Product hiện
hành. Quyền đọc snapshot và quyền sửa/xóa, audience, gửi duyệt và xuất bản của tác giả theo
[Author Authority](../publication/author-authority.md#3-phạm-vi-đọc-của-kiểm-duyệt-mod-15).
Moderator không thấy PII nhạy cảm và không quản lý tài khoản hay cấu hình hệ thống.

## Giao diện Product

Mobile giữ Khám phá · Bàn viết · Thông báo · Tài khoản. Mục Kiểm duyệt ở Tài khoản. Desktop/tablet
dùng rail hoặc drawer. Moderator vào hàng chờ hoặc mở menu ba chấm tại Reader/Nhận xét, với thao tác
đúng quyền và target. Huy hiệu ở hồ sơ, nhận xét, phản hồi và byline tác phẩm công khai thể hiện vai trò hiện tại của người viết. Huy hiệu biến mất ở lần đọc kế tiếp sau khi bổ nhiệm hết hạn hoặc bị thu hồi.

### Huy hiệu Moderator — hướng A ([#826](https://github.com/loveoverflowcom/vink/issues/826), 04/12/2026)

Mạnh chọn hướng A trong [concept r1](https://drive.google.com/drive/folders/1_H6CkwPb-clp6XGPN4vUVnJsA6WOc2jm). Q01 giữ chữ “Moderator”. Q02 đặt huy hiệu cạnh tên tác giả trên tác phẩm đã công khai. Concept minh họa thiết kế, còn tình trạng VDR theo kho quyết định.

| Mục | Đặc tả |
| --- | --- |
| Vùng | Hồ sơ công khai, nhận xét gốc, phản hồi, Reader và thẻ tác phẩm/feed công khai có tên tác giả. Huy hiệu đi cùng vùng bút danh, ngoài liên kết hồ sơ và tách khỏi tiêu đề tác phẩm. |
| Hình thức | Viên không tương tác, ngay sau bút danh: icon khiên-dấu-tích 14px (16px ở hồ sơ), chữ “Moderator” 12px (13px ở hồ sơ) đậm 600, cao 22px (26px ở hồ sơ), bo `radius.full`. |
| Màu | `secondary-container` / `on-secondary-container`, viền trong 1px `outline-variant`. Không dùng `error`, `tertiary` hay `primary-container`. |
| Tương phản | Chữ trên nền viên: 11,14:1 (sáng), 7,87:1 (tối), tính từ giá trị `tokens.css` ngày 04/12/2026. Ranh giới viên so với thẻ chỉ 1,09–1,67:1; chữ mang nhận diện nên chấp nhận, không dựa vào màu. |
| Truy cập | Chữ thật, không `title`, không tooltip, không liên kết. Tên truy cập đọc “Bút danh, Moderator”. Icon `aria-hidden`. |
| Cột hẹp | Khi byline hẹp (container ≤ 14rem), viên xuống dòng dưới bút danh theo container query hiện có. |
| Không hiện | Hạn, người cấp, nguồn cấp, reviewer và ca đã xử lý. Ẩn viên nếu cờ thiếu hoặc false, tác giả đã xóa, nhãn trung tính hay danh tính chưa xác minh. Viên chỉ nhận diện vai trò của tác giả. |

Thứ tự đọc của vùng danh tính là bút danh rồi huy hiệu. Khi cột hẹp, viên xuống dòng bên dưới vùng tên. Kiểm trên trình duyệt thật với desktop, tablet, 320px và 390px, chữ 100% và 200%, sáng/tối và bút danh dài có dấu. Đo tương phản và kiểm cây truy cập ở cả hai theme.

App lấy cờ tác giả theo bổ nhiệm Moderator toàn Vink còn hiệu lực và standing hiện hành trong lần đọc. Reader và danh sách tác phẩm tính cờ cùng projection công khai. Khi cờ đổi, ETag của payload công khai đổi theo. Feed Đang theo dõi kiểm lại cờ của thẻ giữ lại cùng quyền đọc.

[#555](https://github.com/loveoverflowcom/vink/issues/555) giữ màn hình Staff ở ngoài Product, giữ
luồng tác giả và URL cũ đã retire. Lát Moderator bổ sung trải nghiệm cộng đồng theo quyền. Kiểm
responsive, bàn phím/focus, direct URL, đăng xuất/thu hồi, phản hồi đến muộn và cache theo phạm vi
quyền ở CSR và SSR/hydrate.

## Works, Comments và vòng đời ca

| Chế độ | Works | Comments V1 |
| --- | --- | --- |
| Human | Ca chờ người có quyền. Không phát kết quả tự động. | Duyệt thủ công và hậu kiểm theo [policy của thảo luận](../discussion/README.md). |
| AI | App chỉ áp kết quả đủ điều kiện của evaluator. AI thật phụ thuộc [#182](https://github.com/loveoverflowcom/vink/issues/182) và MOD-06. Lỗi/timeout được retry theo giới hạn. Hết retry, output hỏng hoặc không đủ căn cứ giữ ca chờ người. | Giữ luồng thủ công/hậu kiểm. |
| Hybrid | Ca đủ điều kiện vào evaluator. Ca cần xem thêm ở hàng chờ người. Ưu tiên Hybrid khi AI thật đạt qualification. Kết quả người có thẩm quyền trên cùng revision thắng callback muộn. | Giữ luồng thủ công/hậu kiểm. |

Mock bootstrap #536 vẫn là ngoại lệ hiện có cho gửi duyệt Works, ghi nguồn mock có kịch bản,
không đọc nội dung. Dùng đúng binding target, revision/digest, job/evaluation, policy và decision
version. Kết quả trùng, sai binding, stale, đến sau khi rút/xóa hoặc người có quyền đã quyết định
đều không ghi đè. MOD-14 chuyển việc mới và việc tự động đang chờ sang ca người. Kết quả đang chạy
mất hiệu lực. Bật lại chỉ áp lượt gửi mới. Tắt consumer bằng cấu hình là dừng vận hành. Ca không tự
được chuyển khi consumer ngừng, theo [sổ triển khai](implementation.md).

ReviewCase có hàng chờ, nhận ca độc quyền, trả ca, chuyển lên Admin và Admin tiếp quản có lý do.
Khi người nhận mất quyền thực tế, ca trở về hàng chờ khi bổ nhiệm hết hiệu lực.
CAS trên ca và decision version chặn hai người cùng nhận hoặc kết luận, đồng thời giữ audit và
lý do khi một kết luận thành công. Từ chối revision mới không dời con trỏ bản cũ đang công khai.
Hậu kiểm trên bản công khai hoặc nhận xét kiểm đúng target/version và giới hạn của MOD-13/15.

## Mức duyệt của bài bot

<!-- vdr: active VDR-REVIEW-LEVEL@r2 -->

[MOD-17](README.md#mod-17) đã có [lưu mức và phân quyền ca](implementation.md#phân-quyền-ca-theo-mức-duyệt-1283)
và [tạm dừng duyệt khi bot bị đình chỉ](implementation.md#đình-chỉ-bot-tạm-dừng-duyệt-đăng-1284) ở App.
Lý do biên tập chỉ áp dụng khi từ chối bản bot đang chờ. Chủ sản phẩm chốt hướng ngày 24/12/2026 trong
[#1269](https://github.com/loveoverflowcom/vink/issues/1269). [VDR-REVIEW-LEVEL@r2](../../decisions/proposals/moderation/VDR-REVIEW-LEVEL.r2.toml) đã được duyệt ngày 30/12/2026.
Theo Q2, thành viên không gửi `review_level` thì theo bảng chế độ ở mục trên. Nếu gửi, họ nhận `403`.

| Mức có hiệu lực | Moderator, phiên Product | Admin, phiên Staff |
| --- | --- | --- |
| `moderator` | Thấy, nhận và kết luận ca | Thấy, nhận và kết luận ca |
| `admin` | Không thấy ca qua danh sách, tổng số hay link trực tiếp. Không đọc, nhận hay kết luận | Thấy, nhận và kết luận ca |

Ghế Admin không cấp quyền kiểm duyệt trên Product. Người giữ ghế chỉ có quyền Moderator trên Product khi có bổ nhiệm Moderator còn hiệu lực và đủ điều kiện theo [MOD-11](README.md#mod-11). Ca mức `admin` đòi hỏi phiên Staff và quyền Admin hợp lệ.

**Mức giữ theo tác phẩm.** Mức có hiệu lực là mức cao hơn giữa lần nộp này và mức cao nhất tác phẩm từng yêu cầu.
Ví dụ, bot nộp bản 1 của tác phẩm A ở mức `admin` và bị từ chối. Bot sửa rồi nộp bản 2 ở mức `moderator`. Bản 2 vẫn chờ
Admin. Tác phẩm B không bị ảnh hưởng. Theo N12, chuyển cấp hoặc trả ca chỉ thay đổi điều phối, giữ nguyên mức của tác phẩm.

**Thu hồi tách khỏi duyệt.** Bản 1 đang công khai do Admin duyệt, bản 2 chờ Admin. Moderator thu hồi được bản 1 và không
biết có bản 2. Bản 2 giữ nguyên ca, mức và ý định đăng.

**Hai loại lý do khi từ chối bài bot.** Lý do chính sách dùng khi bài vi phạm quy tắc cộng đồng. Lý do biên tập dùng khi bài
an toàn nhưng lạc đề, chất lượng thấp hoặc ít hữu ích, và không được ghi thành vi phạm. Bài của thành viên chỉ có lý do
chính sách ([MOD-01](README.md#mod-01)). Theo N13, thu hồi bài bot đang công khai vẫn cần lý do chính sách.

**Đình chỉ bot.** Yêu cầu tiếp theo của bot bị từ chối. Ca đang chờ được giữ và không duyệt đăng được. Sau khi mở lại, người đủ quyền xử lý tiếp. Thu hồi riêng một
token không ảnh hưởng ca.

**Nơi duyệt trong V1.** Mức `moderator` duyệt tác phẩm tại [`/moderation` trên Product Web](product-moderation-layout.md) (#1298)
hoặc qua API Product. Admin duyệt trong Vink Admin. Không cam kết thời hạn duyệt.

## Phản đối và báo cáo nội dung

Tác giả yêu cầu xem xét quyết định bất lợi đủ điều kiện của AI/Moderator theo MOD-10. Mỗi
decision version có một hồ sơ, replay giữ lý do tùy chọn lần commit đầu. Hồ sơ mở chỉ Admin Staff
có quyền kết luận. Moderator có thể phân loại theo policy, với dữ liệu tối thiểu và không đọc
snapshot/lý do riêng chỉ dành cho người kết luận. Admin giữ nguyên hoặc đảo với lý do, phiên bản
mới, audit và một thông báo đích chính xác. Quyết định Admin là cấp cuối trong V1. Kết luận bản
cũ chỉ công khai đúng bản khi ý định hiện hành còn trỏ tới bản đó.

[#732](https://github.com/loveoverflowcom/vink/issues/732) Q1 lý do tùy chọn và giới hạn đọc. Q2 chỉ phát thông báo khi kết luận. Q3 chuyển riêng tư/xóa tự đóng, không có nút hủy riêng. Q4 vào từ Bàn viết hoặc chi tiết Thông báo. Q5 không SLA/tự kết luận theo thời gian. Gửi trùng
trả lại hồ sơ, quyết định cũ trả `stale_decision`, quyết định Admin trả `final_decision`.
Sửa sai chủ động là lệnh Admin riêng theo policy, đúng target/version, có lý do và audit, nối
quyết định cũ với quyết định mới. Nếu có phản đối đang mở, dùng đường kết luận hồ sơ. Quyền sửa
sai không mở thêm cấp phản đối, không làm sống lại bản riêng tư, đã rút hoặc đã xóa.

User Report V1: API và màn Staff đã có (#800); Product Web chưa có form gửi và hàng chờ báo cáo. Moderator/Admin xem báo cáo trong hàng chờ theo quyền, đóng hoặc
xử lý nội dung theo policy với các phép kiểm thẩm quyền và version thông thường. Lát đó kiểm
hạn chế spam, gom/chặn báo cáo trùng và chứng minh số lượng báo cáo tự nó không đổi nội dung.
Phản hồi kỹ thuật, tài khoản và quyền riêng tư chuyển Admin. Dữ liệu nhạy cảm không đi vào
queue Moderator. Báo cáo nội dung và phản đối của tác giả là hai luồng riêng.
Mạnh chọn [OP-05 A](README.md#mod-16) ngày 04/12/2026.
Chỉ thành viên có phiên Product và standing Active được gửi theo [MOD-16](README.md#mod-16).
Biên nhận gắn với người gửi. Moderator toàn Vink thấy Works và
Comments trong một hàng chờ sau kiểm tự né, với metadata và mã lý do. Staff đọc lời gửi và lịch sử
cho phản hồi tài khoản, quyền riêng tư, kỹ thuật và báo cáo đã được chuyển cấp. Đóng nội dung với
`actioned` liên kết quyết định hậu kiểm trên đích đúng phiên bản. [Hợp đồng HTTP](../../../services/vink-app/contracts/http/v1/README.md#user-report-v1-800)
ghi các giới hạn và trạng thái.

Theo [`VDR-REPORT-RESOLUTION@r2`](../../decisions/signoffs/moderation/VDR-REPORT-RESOLUTION.r2.toml)
(`PRODUCT_CONFIRMED` ngày 30/12/2026), quyết định sửa sai rút đúng bản bị báo cáo được tính là “Đã xử
lý”, và có thêm kết luận “Đóng do nội dung đã thay đổi” (`content_changed`) cho cả Moderator và Admin,
mỗi vai trò trong luồng của mình ([#1461](https://github.com/loveoverflowcom/vink/issues/1461)). App kiểm
lại điều kiện dưới khóa trong giao dịch ghi và trả sẵn `resolution_options` trong chi tiết Staff để Admin
chỉ hiển thị kết luận và quyết định hợp lệ theo cùng quy tắc.

## Lịch sử và dữ liệu được xem

| Người xem | Dữ liệu |
| --- | --- |
| Công chúng | Nội dung hiện công khai, trạng thái đọc theo Author Authority và huy hiệu Moderator hiện hành. Không có định danh theo ca. |
| Tác giả / người viết nhận xét | Quyết định trên nội dung của mình, lý do/lời nhắn được phép, nguồn người hoặc cơ chế (không gọi mock là AI thật), trạng thái và kết luận phản đối của mình. |
| Moderator | Ca/báo cáo trong phạm vi, bản công khai hoặc đúng snapshot ca mở có quyền đọc. Ghi chú nội bộ theo quyền. Không tra danh tính reviewer theo từng quyết định. |
| Admin có quyền trên Staff | Từ tác phẩm/ca tra quyết định hiện hành, nguồn và chuỗi theo thời gian, danh tính nội bộ, lý do/lời nhắn và kết luận xét lại. Tương tự với nhận xét. Thân nội dung vẫn chịu MOD-15 và Author Authority. |
| Evaluator | Chỉ snapshot và metadata cần thiết của job mở. Không truy lịch sử hay nội dung riêng. |

| Dữ liệu cần truy | Nguồn đang có và phần còn thiếu |
| --- | --- |
| Target, version, căn cứ, thời điểm | **Works.** `work_revision_decision_history` theo work/revision/decision version, nối `moderation_cases` và `work_appeals` khi có. Revision/case giữ binding và digest. **Comments.** `comment_moderation_decisions` theo comment/version, action, thời điểm và audit của writer thảo luận. Kiểm khả năng nối nội dung/version cụ thể trước khi mở projection. |
| Actor và nguồn quyền | **Works.** `actor_id`, `provenance_kind`, grant, case và audit thư mục. **Comments.** `moderator_id` và provenance ghế/grant ở schema governance. Dùng principal ổn định, không lấy handle hay grant hiện tại để suy người đã duyệt. |
| Evaluator, policy/model và nguồn hệ thống | **Works.** policy version, evaluation/job ID, scenario và [provenance bootstrap](implementation.md). `ai_approved` cùng job mock là mock; `legacy_bootstrap` và `policy_rereview` giữ nguồn hệ thống tương ứng. Lát provider thật phải cung cấp nguồn/model version truy được khi biết. |
| Kết quả, lý do/lời nhắn, quan hệ quyết định | Rows theo thứ tự version trong revision, code lý do, `reason`, `evaluator_message`, case và `appeal_id` khi đã lưu. Đặt các revision của cùng work theo thời gian, nhận biết phiên bản được thay/xét lại từ binding và hồ sơ. Audit nhận/trả/thu hồi riêng với outcome nghiệp vụ. |
| Dữ liệu cũ | Rows trước khi có audit/job/message hoặc bị purge có thể thiếu actor, model, lý do hay liên kết. Hiển thị nguồn hệ thống khi có dấu xác thực, đánh dấu phần thiếu khi chưa có căn cứ. API và màn lịch sử đã có ở Vink Admin. |

Giả sử r1 được mock duyệt và công khai. R2 bị Moderator từ chối nên r1 vẫn công khai. Một ca
hậu kiểm thu hồi r1. Tác giả mở phản đối đủ điều kiện trên quyết định của r1 rồi gửi r3. Admin
duyệt r3 khi ý định công khai còn trỏ r3. Nếu Admin đảo quyết định r1 trong hồ sơ ấy, ghi kết
luận riêng theo version r1. Con trỏ r3 không đổi. Có thể đi từ r3 về các lần duyệt, từ chối và thu hồi trước đó bằng ID
và chuỗi version. Đổi handle hoặc thu hồi grant của Moderator không thay bằng chứng cũ. Ca nhận
xét tương tự có thể lần từ quyết định duyệt qua ẩn và khôi phục cùng bản. Bản đã đổi hoặc tác giả
đã gỡ không được hồi sinh bằng thao tác khôi phục cũ.

History append-only trong vòng đời nghiệp vụ. Retention/xóa và [giới hạn dữ liệu](../publication/author-authority.md)
vẫn áp dụng. Admin tra lịch sử metadata, còn thân bài chỉ theo các đường đọc được phép. Không
sao chép nháp, bản cũ, nội dung nhạy cảm hay payload vào log/audit để bù thiếu lịch sử.

## Phép đo của lát triển khai

Lấy baseline và candidate release trên cùng máy, toolchain, profile, target/features, browser,
kịch bản mạng và cache cold/warm. Đo CSR và SSR/hydrate cho Guest/Member/tác giả thường, thêm
luồng Moderator để đo chi phí vào hàng chờ. Ghi SHA, mẫu đo, WASM Brotli, transferred bytes,
startup, hydration, request count và ledger theo endpoint. Giữ projection CurrentAccount và
`GET /auth/session` hiện có. Khi không có quyền, queue không render, hydrate, prefetch hay khởi tạo
fetch, và không thêm round-trip xác thực.

Khoảng 25–30 KB Brotli hoặc 3–5% WASM nén là cảnh báo mềm để tìm nguồn tăng và tối ưu trước merge.
CHOICE-PERF-01 so bundle chung với tách/lazy-load theo tải thực, chi phí build, cache và bảo trì.
[Vink Admin](../../engineering/web-preview-boundary.md#vink-admin-và-cách-ly-build) đã thay consumer
build Staff của #746; số đo Product trước/sau giữ ở PR của từng lát. Phép đo fixture không thay baseline của giao diện Moderator.

## Owner triển khai và bằng chứng cần thu

| Lát | Nền đã có trên develop | Bằng chứng còn cần thu |
| --- | --- | --- |
| Quyền và phiên | [#744 / PR #767](https://github.com/loveoverflowcom/vink/pull/767) tách purpose tại Identity/App. [#745 / PR #779](https://github.com/loveoverflowcom/vink/pull/779) tách router theo capability và writer chung. | Dùng App, Identity và PostgreSQL thật để kiểm preset cùng grant cũ, hai phiên cùng principal, thu hồi đang chạy, tự né, đúng target và version. AC-02, 06, 07, 10. |
| Ca Works/Comments | [Sổ triển khai](implementation.md) có worker mock, hàng ca, grant, audit và authority của Comments. [#182](https://github.com/loveoverflowcom/vink/issues/182) sở hữu qualification tiếng Việt của AI thật. | Dùng PostgreSQL và worker để kiểm ba chế độ Works, binding và nguồn riêng, claim/release/takeover, race, retry, dừng và callback muộn. Đối chứng Comments không kích hoạt AI. AC-03, 07. |
| Product Web | #555 bỏ màn Staff và giữ chi tiết tác giả. | Browser thật cho navigation, hàng chờ, menu, huy hiệu và cache theo quyền. [LayoutSpec R2 màn duyệt tác phẩm](product-moderation-layout.md) và màn ở `/moderation` theo [#1298](https://github.com/loveoverflowcom/vink/issues/1298). Hàng chờ nhận xét chưa có màn. So release theo AC-04, 09, 10. |
| Admin, lịch sử và phản đối | [#732 / PR #757](https://github.com/loveoverflowcom/vink/pull/757) có vòng đời phản đối và thông báo. Kiểm IME hệ điều hành còn mở ở #732. [Vink Admin](../../../apps/vink-admin-web/README.md) có shell bốn nhóm, đăng nhập hai yếu tố, phiên 8 giờ, xác thực lại 5 phút theo [VDR-STAFF-SECURITY@r1](../../decisions/proposals/account/VDR-STAFF-SECURITY.r1.toml) (`PENDING`) và điều khiển tự động duyệt MOD-14; [edge](../../../infra/production/admin-edge.md) chưa kích hoạt. | Dùng PostgreSQL, HTTP App và browser Staff để kiểm lịch sử theo version, provenance legacy và đổi handle/thu hồi, privacy và retention, phân loại phản đối và sửa sai. Diễn tập Q14 và ghế cuối ở môi trường cô lập. AC-05, 06, 11, 13. |
| Báo cáo nội dung | API báo cáo và màn Staff đã có (#800). Product Web chưa có form gửi và hàng chờ báo cáo. | PR V1 riêng sau lõi Moderator. Kiểm submit, trùng/spam, quyền hàng chờ, xử lý theo policy và định tuyến phản hồi nhạy cảm. AC-05, 12. |

Bằng chứng đã có giữ SHA và phạm vi của PR gốc. AC-01 và AC-08 theo dõi nguồn, render và đối
chiếu đặc tả. Mỗi lát runtime ghi lệnh, SHA, kết quả và giới hạn ở nơi sở hữu.
