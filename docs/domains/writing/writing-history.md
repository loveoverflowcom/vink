# R9 · Lịch sử sáng tác

Tối qua tác giả viết xong một bài thơ, sáng nay thay khổ cuối rồi đóng trình soạn thảo.
Bài chưa từng gửi duyệt. Nếu đã bật lịch sử và còn mốc đầu ngày, tác giả có thể mở lại bản trước lần sửa đầu
tiên, chép riêng một khổ hoặc khôi phục cả bài. Nếu đổi ý, tác giả còn mốc
ngay trước lần khôi phục. Các câu gõ rồi bỏ giữa hai mốc có thể không còn.

| Chiều | Phạm vi |
| --- | --- |
| Sản phẩm | [VDR-WRITING-HISTORY@r1](../../decisions/proposals/editor/VDR-WRITING-HISTORY.r1.toml) đã được [chủ sản phẩm duyệt ngày 13/12/2026](../../decisions/signoffs/editor/VDR-WRITING-HISTORY.r1.toml) (`PRODUCT_CONFIRMED`). |
| Kiến trúc | Đề xuất trong tài liệu này. Dùng App và PostgreSQL hiện có. |
| Giao diện | [LayoutSpec R9](writing-history-layout.md): Chi tiết lưu → dialog lớn hai vùng, toàn màn hình khi hẹp. Hướng đã chọn, chưa có mốc hình được duyệt. |
| Triển khai | `NOT_IMPLEMENTED`. App và Product Web chưa có API, bảng, tác vụ dọn hay màn hình lịch sử nháp. [Preview Leptos](writing-history-layout.md#thành-phần-cần-có) dùng dữ liệu mẫu trong bộ nhớ. |
| Bằng chứng | Đối chiếu tài liệu và mã tại [e620c2ac](https://github.com/loveoverflowcom/vink/commit/e620c2ac71b1c131e954e52a3bd76d861920ebcb). Các ca ở cuối là kế hoạch kiểm. |

## Ranh giới của một mốc

| Đối tượng | Ai sở hữu và khi nào thay đổi |
| --- | --- |
| Chữ đang gõ, vùng chọn, IME và hoàn tác | Trình soạn thảo giữ trong phiên. Lịch sử máy chủ không cứu được phần chưa gửi lên. |
| Nháp đang viết (`WorkingDraft`) | [App lưu nháp](../../../services/vink-app/src/persistence/postgres.rs) cập nhật một hàng theo chủ sở hữu và `DraftVersion`. Số phiên bản giúp phát hiện xung đột, tự nó không giữ văn bản cũ. |
| Mốc sáng tác (`DraftCheckpoint`, đề xuất) | Miền Viết giữ một bản nháp cũ bất biến trong thời hạn cho phép. Mốc thuộc đúng một tác phẩm và một lần bật lịch sử. |
| [Bản đã gửi](../publication/submitted-revision.md) | Publication sở hữu `RevisionId`, nội dung bất biến và thẻ khi gửi. Màn “Xem bản đã gửi” tiếp tục đọc theo quyền hiện hành. Muốn gửi nội dung cũ, tác giả khôi phục vào nháp rồi chủ động gửi qua luồng hiện có. |
| Bản đang đăng và kết luận duyệt | Publication và Moderation quyết định theo từng revision. Khôi phục nháp không đổi con trỏ, ý định, phản đối, số liệu, nhận xét hay thẻ. |

Yêu cầu [WR-07](README.md#wr-07) kế thừa [WR-01–03](README.md#wr-01), [INV-01, 02, 05, 08](../../architecture/system-invariants.toml)
và [MOD-05](../moderation/README.md#mod-05). R9 chưa gồm so sánh từng dòng, đặt tên hay ghim
mốc, xuất lịch sử [WR-06](README.md#wr-06), chia sẻ, khôi phục bài đã xóa hoặc đồng bộ ngoại tuyến.

## Ba lựa chọn đã chốt

Chủ sản phẩm chọn phương án A ở cả ba dòng theo [quyết định r1](../../decisions/proposals/editor/VDR-WRITING-HISTORY.r1.toml).

| Tình huống | A · Đã chọn | B · Đánh đổi |
| --- | --- | --- |
| Tác giả chưa từng đồng ý giữ thêm bản nháp | Tắt mặc định từng bài. Bật sau khi biết sẽ lưu toàn văn và cách xóa. Tác giả kiểm soát bản riêng nhưng phải bật trước sự cố. | Tự bật cho mọi bài sau thông báo. Giúp nhiều người tìm lại bản cũ hơn, đồng thời tạo thêm bản sao cả cho tác giả chỉ muốn giữ bản mới nhất. |
| Viết nhiều giờ hôm nay rồi tháng sau muốn tìm lại đoạn cũ | Giữ mốc gần, mốc theo ngày và mốc an toàn riêng. Một buổi viết dài vẫn để lại lịch sử các ngày trước. | Chỉ giữ 30 mốc thường gần nhất trong 30 ngày cùng 5 mốc an toàn. Dễ giải thích hơn, nhưng khoảng 7,5 giờ viết liên tục có thể đẩy hết mốc thường cũ. |
| Muốn quay lại bản trước trên cùng tác phẩm | Xem trước, xác nhận rồi thay nháp và giữ bản vừa thay. Tác giả tiếp tục viết đúng bài. | Chỉ xem và tự chép đoạn cần dùng. Ít rủi ro ghi đè hơn, nhưng phải tự xử lý tiêu đề, định dạng và nội dung dài. |

## Khi nào ghi và bỏ mốc

**Đồng hồ và nội dung.** App dùng giờ máy chủ khi quyết định dưới khóa. Phân biệt giờ lưu nháp
gốc với giờ chụp mốc. Nếu bài nằm yên ba tháng, mốc tạo ở lần sửa hôm nay bắt đầu tính hạn
từ hôm nay. Giao diện dùng giờ địa phương và giải thích ngày tính hạn mức theo UTC.
Lưu đúng [tài liệu chuẩn](document-source-format.md) gồm định dạng, nguồn nguyên văn và tiêu đề
hợp lệ. Kiểm H1 Markdown, giữ tiêu đề rỗng hợp lệ của Mặc định, CRLF, NFD, dòng trống và dấu cách.
So sánh đúng bộ ba này. Chỉ đổi thẻ, lưu trùng, mở xem, gửi duyệt hoặc yêu cầu lưu bị từ chối
đều không tạo mốc. Bỏ qua phiên bản 1 trống lúc tạo bài, kể cả khi thao tác đầu tiên là chọn lại định dạng.

**Chọn mốc trước khi thay nháp.** Kiểm tra theo thứ tự sau.

1. Lịch sử tắt thì lưu như hiện nay. Khi bật, chưa nhân đôi ngay nháp đang có.
2. Nếu khôi phục hoặc đổi định dạng, chụp một mốc an toàn bất kể nhịp thường.
   Nếu khôi phục cùng nội dung, trả kết quả không đổi. Không tăng phiên bản hay chụp bản thừa.
3. Với thay đổi khác, chụp mốc thường đầu tiên trong ngày UTC hoặc khi đã qua ít nhất
   15 phút từ mốc thường gần nhất. Chụp bản đã lưu **trước** thay đổi. Đây là lấy mẫu lúc
   ghi, không chạy đồng hồ nền trên thiết bị. Lưu thủ công và tự lưu tuân cùng quy tắc.

**Hạn mức từng tác phẩm đang bật.** Loại mốc có tuổi từ 720 giờ trở lên. Trên tập còn hạn,
lấy hợp ba nhóm dưới đây. Mốc thuộc hai nhóm chỉ có một bản. Xếp thứ tự theo giờ chụp, dùng
phiên bản nháp gốc để phân định khi trùng giờ. Mốc đã loại không được chọn lại. Ghi nhận ngay khi chụp mốc nào là mốc đầu ngày để
không tự nâng mốc thứ hai lên thay khi mốc đầu hết hạn.

| Nhóm | Số tối đa | Lý do |
| --- | ---: | --- |
| Mốc thường mới nhất | 12 | Tìm lại các lần sửa gần nhau |
| Mốc thường đầu tiên của mỗi ngày UTC có ghi, lấy 30 ngày gần nhất có mốc | 30 | Giữ điểm bắt đầu của các ngày viết |
| Mốc an toàn mới nhất | 5 | Quay lại sau khi chọn nhầm bản hoặc đổi định dạng |

Ví dụ lúc 08:00 UTC, v17 được thay bằng v18, giữ v17. Lúc 08:06 lưu v19, bỏ qua v18.
Lúc 08:15 lưu v20, giữ v19. Lúc 08:16 khôi phục v17, giữ v20 và tạo v21 có chữ của v17.
Bản v17 cũ vẫn hết hạn theo mốc 08:00. Lần khôi phục thứ sáu có thể đẩy mốc an toàn đầu
tiên ra sớm. **30 ngày là trần**, không hứa có đủ 30 ngày hay đủ 47 mốc.

## Quyền và thao tác trong trình soạn thảo

- Hiển thị “Lịch sử sáng tác” trong phạm vi một bài. Lần đầu giải thích “Bật để giữ các
  bản nháp cũ trên máy chủ tối đa 30 ngày. Chỉ bạn xem được. Tắt sẽ xóa lịch sử của bài này.”
  Khi bật mà chưa có mốc, giải thích sẽ có mốc khi thay đổi nháp đã lưu. Lỗi tải cho phép thử lại.
- Danh sách chỉ lấy thông tin từng mốc. Mở chi tiết ở chế độ chỉ đọc, giữ nguyên vùng viết. Cho biết rõ nếu mốc dùng định dạng khác với nháp.
  Xác nhận “Thay nội dung và định dạng của bản nháp? Bản đang viết sẽ được giữ trong lịch sử.
  Thẻ và bản đang đăng vẫn giữ nguyên.” Hủy không ghi gì.
- Cho xem khi đang viết. Chỉ cho thay khi đã kết thúc IME, chữ và thẻ đã được xác nhận,
  không còn yêu cầu lưu đang chạy hay xung đột. Nếu chưa đủ, giữ nguyên chữ và cho lưu hoặc
  thử lại. Trong lúc thay, khóa sửa ngắn hạn và ngăn tự lưu bản cũ. Sau lỗi hoặc mất phản hồi,
  giữ vùng viết và đối chiếu lại phiên bản. Phản hồi đến muộn không được thay chữ mới.
- Xác nhận riêng khi tắt “Xóa toàn bộ lịch sử sáng tác của bài này? Bản nháp hiện tại và
  các bản đã gửi vẫn giữ nguyên.” Đổi tài khoản, mất quyền hoặc tắt thì bỏ dữ liệu lịch sử
  đang giữ trong bộ nhớ. Không đưa toàn văn vào URL, HTML dựng sẵn, lưu trữ ngoại tuyến,
  thông báo, log, phân tích, tìm kiếm công khai hoặc nhà cung cấp AI.

## Hợp đồng và giao dịch đề xuất

[Miền nháp](../../../services/vink-app/src/domain/draft.rs) quyết định chọn mốc và thời hạn
từ dữ kiện đầu vào. [Lớp ứng dụng](../../../services/vink-app/src/application/drafts.rs) điều phối.
Adapter PostgreSQL lưu trạng thái bật theo WorkId, số thế hệ tăng khi bật/tắt, mốc có ID riêng,
phiên bản nguồn, hai thời điểm, lý do, nội dung và hạn. Ràng buộc duy nhất theo tác phẩm,
thế hệ và phiên bản nguồn. Không dùng chung kho với revision hay dùng hash làm quyền đọc.

| Ý định từ Web, tên tạm | Đầu vào và kết quả |
| --- | --- |
| Xem danh sách | WorkId → trạng thái bật, thế hệ và tối đa 47 dòng theo thứ tự từ mới đến cũ, có ID, thời gian, lý do, định dạng và hạn tối đa. Không gửi nguồn. |
| Xem mốc | WorkId và ID mốc → tiêu đề và tài liệu của đúng mốc còn quyền. |
| Bật hoặc tắt | WorkId, trạng thái đích, thế hệ dự kiến và khóa lệnh → trạng thái và thế hệ sau ghi. |
| Khôi phục | WorkId, ID mốc, thế hệ, phiên bản nháp dự kiến và khóa lệnh → kết quả và phiên bản đã ghi. Web đọc lại nháp hiện hành trước khi tiếp tục. |

Áp dụng phiên Product, kiểm nguồn yêu cầu ghi và `no-store` theo
[hợp đồng App](../../../services/vink-app/contracts/http/v1/README.md). Khách cần đăng nhập.
Với người đã xác thực, trả cùng lỗi không tìm thấy cho sai chủ, sai bài, bài đã xóa, mốc
không tồn tại, hết hạn hoặc đã tắt. Vai trò Staff không tạo quyền. Tách lỗi phụ thuộc
không khả dụng khỏi danh sách rỗng. Đọc quyền và mốc trong cùng ảnh chụp dữ liệu.

Ghi theo thứ tự khóa tương thích với xóa bài và xóa tài khoản. Kiểm lại phiên, chủ thể,
quyền sở hữu, vòng đời hoạt động, thế hệ và phiên bản dưới khóa. Tuần tự hóa các thao tác cùng
bài với lưu nháp và dọn mốc. Khi khôi phục, kiểm hạn sau khi chờ khóa, lấy nội dung từ máy chủ,
tạo mốc an toàn, ghi nháp với phiên bản tăng một, loại mốc vượt hạn mức và ghi biên nhận
trong cùng giao dịch. Nếu việc loại mốc đẩy chính mốc được chọn ra, dùng bản đã đọc dưới khóa.
Lỗi bất kỳ thì hủy cả lần thay. Hai tab cùng sửa chỉ một lệnh thắng, tab kia nhận xung đột.

Biên nhận chỉ giữ khóa, định danh, tham số tối thiểu và kết quả phiên bản. Kiểm quyền hiện tại
trước khi phát lại. Cùng khóa và tham số trả kết quả lần đầu, không vượt hàng rào xóa, không
trả chữ cũ. Cùng khóa khác tham số bị từ chối. Sau khi dọn biên nhận, phiên bản hoặc thế hệ
cũ vẫn chặn lặp. Nếu lỗi riêng ở bước tạo mốc thường, quay lại điểm lưu giao dịch và báo thiếu
mốc cùng kết quả lưu thành công. Lỗi của giao dịch chính vẫn là lỗi lưu. Cần biểu diễn riêng
trong hợp đồng JSON và Protobuf, không báo thành công nếu chưa xác nhận được giao dịch.

## Thu hồi và dọn dữ liệu

| Sự kiện | Hiệu lực với lịch sử |
| --- | --- |
| Chuyển riêng tư, bị từ chối hoặc bị thu hồi xuất bản | Giữ lịch sử khi tác phẩm vẫn hoạt động và người viết còn quyền với nháp. |
| Hết hạn, vượt hạn mức | Truy vấn và lệnh thay loại ngay cả khi tác vụ dọn chưa chạy. Đánh dấu loại ngay khi vượt hạn mức. |
| Tắt rồi bật lại | Đóng thế hệ cũ trong giao dịch tắt. Không cho tab cũ bật lại bằng yêu cầu trễ. |
| Xóa tác phẩm | Dùng [giao dịch xóa bài](../publication/implementation.md#tác-giả-xóa-tác-phẩm-691) để chặn mọi đường vào. WorkId còn tồn tại nên không trông chờ xóa dây chuyền. |
| Xóa tài khoản | Đưa mốc mọi thế hệ vào [luồng DEL](../accounts/account-deletion.md), cả bài đã xóa trước đó. Không xác nhận hoàn tất khi còn nội dung cần dọn. |

Với riêng mốc mới, r1 quy định dọn dữ liệu chính ngay khi có thể, muộn nhất 24 giờ từ lúc
mất hiệu lực đầu tiên. Khi hết hạn, tính từ thời điểm hết hạn dù tác giả không quay lại.
Đây là hạn dọn sau khi chặn đọc, không phải thời gian ân hạn. Dọn theo lô có thể chạy lại,
theo dõi tuổi mốc quá hạn lâu nhất và báo lỗi khi vượt hạn. Không giữ bản sao nội dung
trong biên nhận. Khi phục hồi hạ tầng, áp lại lần tắt, lần loại, xóa bài, xóa tài khoản
và hạn theo giờ hiện tại trước khi mở đọc. Thiếu căn cứ thì giữ đóng lịch sử.

**Phạm vi phê duyệt.** [O-08 và O-10](../publication/README.md) đều còn r1 `OPEN`,
r2 `PENDING`. Xóa từng bài hiện chặn đọc và giữ dữ liệu dưới hàng rào xóa. [DEL-04 và DEL-08](../accounts/README.md#del-04)
đã quy định dọn khi xóa tài khoản, còn [proposal tài khoản](../../decisions/proposals/account/VDR-ACCOUNT-DELETION.r1.toml)
đang chờ ký. Quyết định R9 chỉ cho phép dọn mốc sáng tác mới theo hạn riêng. Không suy quyền dọn nháp hiện tại, revision hay hồ sơ duyệt.

## Chi phí và thứ tự triển khai dự kiến

Giữ bản đầy đủ giúp đọc độc lập và xóa từng mốc. Chuỗi sai khác cần dựng lại văn bản và
giữ các bản nền khi hết hạn. Dùng lại bảng revision sẽ kéo nội dung riêng vào luồng xuất bản
và quy tắc bất biến khác. [RFC lưu trữ](content-storage-proposal.md) còn chờ duyệt.
Với [trần nguồn 2 MiB](draft-http-budget.md), 47 mốc là cận trên 94 MiB nguồn còn hiệu lực
mỗi bài. Giả sử nguồn 20 KiB thì 47 mốc cộng lại là 940 KiB. Chưa tính hàng chờ dọn,
chỉ mục, nén, WAL, bản sao và sao lưu. Đây là phép tính, chưa đo tải. Lưu ý việc đổi định dạng
liên tiếp có thể tạo nhiều dữ liệu chờ dọn dù hạn mức đọc nhỏ. Ưu tiên xóa phần vượt trần
ngay trong giao dịch và đo trước khi mở rộng.

1. **App, quy tắc và hợp đồng.** Kiểm bằng đồng hồ giả tại biên 15 phút, nửa đêm UTC, 720 giờ,
   mốc trùng nhóm, lần an toàn thứ sáu, lưu trùng và bật lại. Chốt biểu diễn lỗi và mẫu
   JSON/Protobuf tương thích với bên gọi cũ.
2. **PostgreSQL và vòng đời.** Migration bổ sung, không sao chép lịch sử cũ. Kiểm lưu đồng thời,
   mất phản hồi, xóa trong lúc thay, dọn trễ, DEL và phục hồi từ bản sao. Đo độ trễ lưu,
   byte ghi và tốc độ dọn trên bài ngắn, dài và đổi định dạng liên tục. Nếu không giữ được
   hạn dọn hoặc ảnh hưởng lưu nháp, giữ tắt và xem lại cách lưu.
3. **App và Web.** Chỉ mở sau khi đường chặn và dọn hoạt động. Kiểm tài khoản khác, Staff,
   dò ID, hai tab, IME, mất mạng, thơ và Markdown. Xác nhận bản đang đăng và bản chờ vẫn
   nguyên sau khi khôi phục. Khi lùi bản, khóa lệnh mới, tiếp tục chặn đọc sai quyền và dọn
   dữ liệu đã thu thập. Không quay về writer cũ bỏ qua chính sách khi còn bài đang bật.
