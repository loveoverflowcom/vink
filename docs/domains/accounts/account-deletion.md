# Vòng đời xóa tài khoản

[DEL-01–08 trong PRD](../../product/requirements.md#147-xóa-tài-khoản) và [#297](https://github.com/loveoverflowcom/vink/issues/297) sở hữu quy tắc nghiệp vụ. [VDR-ACCOUNT-DELETION@r2](../../decisions/proposals/account/VDR-ACCOUNT-DELETION.r2.toml) `PRODUCT_CONFIRMED` ngày 30/12/2026.

<!-- vdr: active VDR-ACCOUNT-DELETION@r2 -->

**Identity và API Product (#1467, #1468), chưa có giao diện TOTP.** Tài khoản đã bật [xác thực hai bước](two-factor-authentication.md#2-việc-nào-cần-gì) cần thêm mã ứng dụng hoặc một mã dự phòng khi xóa, kể cả khi bị đình chỉ. RPC xác nhận nhận thêm `factor`, kể cả khi không có phiên. Giao dịch xóa dọn khóa, thiết lập, lượt chờ và mọi mã dự phòng. Thư báo dùng mã dự phòng vẫn được gửi. Giao dịch này cũng hủy yêu cầu khôi phục TOTP, chặn thư nhắc và xếp thư báo hủy tới địa chỉ đã xác minh trước khi xóa.

## Xác minh và đồng bộ hai DB

1. Người đang có phiên chỉ cần mật khẩu hiện tại; tài khoản lấy từ phiên. Khách gửi email (hoặc tên đăng nhập cũ) và mật khẩu. Cả hai có thể dùng mã sáu chữ số từ email đã xác minh. Identity so khớp password hash và version dưới khóa account, hoặc tiêu thụ mã theo purpose `delete_account` và email hiện hành của đúng account. Phiên hợp lệ giới hạn thao tác vào account đang dùng: email, tên hoặc mật khẩu của người khác bị từ chối, và lần sai chỉ tính vào account của phiên. Người bị đình chỉ hoặc Identity đã disable dùng cùng luồng xác minh riêng, không cấp phiên. Quy tắc theo [USER-08@r3](../../decisions/proposals/account/USER-08.r3.toml), đã triển khai ở Identity/App ([#1357](https://github.com/loveoverflowcom/vink/issues/1357)) và Vink Web ([#1358](https://github.com/loveoverflowcom/vink/issues/1358)); kiểm chứng trình duyệt của #1358 đang chờ chạy.
2. Identity ghi biên nhận `(account_id, operation_id, accepted_at)`, khóa chủ thể vĩnh viễn và xóa phiên mọi thiết bị, password, email và challenge cũ trong cùng commit. Migrator giữ khóa ngoại với account cũ. Email có thể được cấp lại qua đăng ký mới (DEL-03). Code hiện cũng giải phóng username cho tới khi [#1360](https://github.com/loveoverflowcom/vink/issues/1360) xóa dữ liệu này. App chỉ nhận biên nhận từ Identity qua socket hiện có.
3. App khóa subject cùng đường provisioning, khóa Publication theo WorkId và lấy standing của principal. Một giao dịch ghi hàng rào App và Social, thu hồi handle/alias, gỡ work, dọn quyền truy cập và phát hiệu ứng cho Notifications. Với account chưa có PrincipalId, App vẫn ghi hàng rào để lời gọi provision đến trễ bị từ chối. Hai DB có hai điểm commit. Khi App chưa ghi xong, Identity đã chặn phiên và trình duyệt nhận trạng thái đã tiếp nhận.
4. App đọc lại biên nhận chưa hoàn tất qua socket khi khởi động và mỗi 10 giây. Retry cùng biên nhận xử lý được rollback, restart hay mất ACK. Sau hàng rào App, giao dịch riêng dọn payload và ghi checkpoint. Adapter Social dọn cạnh hai chiều theo lô có checkpoint và đã bỏ chúng khỏi các projection ngay tại fence. Chỉ đánh dấu biên nhận hoàn tất ở Identity khi App đã dọn payload và adapter báo xong. Hạn 30 ngày tính từ `accepted_at`; công việc có thể dọn ngay trong lần đầu và ghi lỗi khi quá hạn.

Tại cutover #607, CLI inventory/retire thay bước xác minh của người dùng bằng phân loại dữ liệu legacy trong maintenance. Cùng hàm `retire` phát biên nhận. Các bước 2–4 áp dụng cho cả account đã có principal và account chưa hoàn tất bút danh. [Runbook](authentication-operations.md#cutover-email-bắt-buộc-607).

## Dữ liệu và quyền đọc

- Retirement của tài khoản dùng cùng writer với [tác giả xóa tác phẩm](../publication/implementation.md#tác-giả-xóa-tác-phẩm-691). Public pointer hoặc author-hidden pointer hợp lệ giữ một trang thay thế và nhận xét đủ điều kiện. Trang đó trả HTTP `no-store`. Bài chưa từng công khai hoặc đã bị thu hồi theo O-17@r2 ghi tác giả xóa không có trang và trả `404`. Dữ liệu `removed` kế thừa giữ trạng thái và tiếp tục trả `404`.
- Giữ WorkId, binding chủ sở hữu, revision ID/digest, lịch sử thao tác và bằng chứng duyệt giới hạn trong DB. Xóa draft, nội dung/tiêu đề revision, slot tag và dữ liệu lượt xem. Ảnh riêng của tác phẩm do Worker [dọn khỏi kho](../writing/editor-images.md#đối-soát-và-dọn-tạm-1217) sau khi chữ đã xóa, cần `VINK_WORKER_MEDIA=reclaim`. Handle đã dùng vĩnh viễn chiếm chỗ và không dẫn tới tài khoản mới.
- Hủy nhận xét pending do người bị xóa viết và nâng version để quyết định đến trễ bị từ chối. Giữ chữ của nhận xét công khai còn hợp lệ. Social bỏ link và chiếu tên trung tính ở cả nhận xét và ngữ cảnh trả lời.
- Saved Works dọn dòng thuộc người lưu ngay tại Social fence. Bookmark của người khác giữ WorkId. Chỉ tác phẩm có trang thay thế mới hiện hàng `author_deleted` trung tính, ghi “Tài khoản đã xóa” và mốc công khai đầu tiên nếu có. Tác phẩm trả Reader `404` tiếp tục bị bỏ khỏi danh sách. App gọi `erase_work` trong giao dịch vì WorkId vẫn tồn tại.
- Notifications nhận work invalidation và các điều chỉnh Thấm/Ưng qua outbox hiện có. Session mất hiệu lực đóng quyền vào inbox. Gateway đọc lại attribution và quyền hiện hành. Các dòng cũ trong DB Notifications theo retention của owner.

## Vận hành

Có thể đóng intake bằng cấu hình sign-in hiện hữu và tiếp tục xử lý biên nhận còn nợ. Giữ cả hai migration và các hàng rào khi sửa hoặc chạy lại. Khi khôi phục hạ tầng, [hàng rào khôi phục](../publication/implementation.md#hàng-rào-khôi-phục) của App giữ serve và worker dừng cho tới khi biên nhận xóa mới hơn snapshot được áp lại (`vink-app recovery reapply` mang cả biên nhận tài khoản) hoặc có bằng chứng replay WAL. Nếu cả hai DB đều trở lại thời điểm trước khi xóa và không còn biên nhận, hàng rào giữ đóng. Các bản sao lưu hạ tầng hiện hữu giữ nguyên.

[HTTP App](../../../services/vink-app/contracts/http/v1/README.md#xóa-tài-khoản) · [Identity RPC](../../../services/vink-identity/contracts/rpc/v1/README.md#xóa-tài-khoản) · [LayoutSpec](account-deletion-design.md)
