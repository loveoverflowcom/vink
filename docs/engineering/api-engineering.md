# Thiết kế và kiểm chứng API Vink

[Tra cứu các thao tác đã lập catalog](../api/README.md). Mỗi dòng tương ứng với một method và đường dẫn đang mount. Pilot gồm xác thực và xuất bản trên Product, xác thực và kiểm duyệt trên Staff. Axum tự phục vụ HEAD cho GET.

## Nguồn sở hữu

| Câu hỏi | Nguồn để sửa hoặc kiểm tra |
| --- | --- |
| Ai có quyền và tác phẩm có thể chuyển sang trạng thái nào? | [Đặc tả miền](../domains/README.md), [quyết định có hiệu lực](../decisions/README.md) và domain của service sở hữu |
| Method, đường dẫn và điều kiện mount thực tế? | [Composition root](../../services/vink-app/src/http/mod.rs) và router được gắn vào từng bề mặt |
| Client gửi hoặc nhận gì? | [Hợp đồng HTTP và fixture](../../services/vink-app/contracts/http/v1/README.md), serializer của provider và decoder của caller. Hợp đồng RPC ở service cung cấp. |
| Tìm thao tác, owner, fixture và test ở đâu? | [Catalog pilot](../../services/vink-app/contracts/http/v1/catalog.toml). Bốn trang trong `docs/api` do xtask sinh. |
| Khóa, kiểm lại quyền và thứ tự commit có tác dụng khi chạy đồng thời? | Test transaction trên PostgreSQL và kiểm chứng qua các tiến trình thật cho ranh giới liên dịch vụ. |

## Ba bề mặt

- **Product HTTP** — `/api/v1`. Xác định Guest, phiên Product hoặc Bearer theo từng route. Các method ghi yêu cầu Origin Product. Nội dung riêng tư dùng `no-store`. Quyền đọc công khai phụ thuộc trạng thái xuất bản hiện tại.
- **Staff HTTP** — `/api/v1/staff` khi đã cấu hình origin Staff. Vink Admin dùng cookie Staff, hai yếu tố khi đăng nhập và ghế Admin cho thao tác nghiệp vụ. GET có thể vắng Origin, nếu có phải khớp, ghi luôn cần đúng Origin. Các thao tác nhạy cảm yêu cầu lần đăng nhập trong vòng 5 phút. Kiểm lại quyền tại ranh giới ghi. [Bảng quyền theo thao tác](../domains/moderation/staff-router.md)
- **Private RPC** — App và worker gọi Identity hoặc Notifications qua Unix socket. Hợp đồng quy định peer UID, mục đích, timeout và kết quả khi phụ thuộc mất kết nối. [Hợp đồng RPC](../api/private-rpc.md)

Khi thiết kế, lập bảng **Actor × Purpose × Carrier × Origin × Scope × State**. Với mỗi ca, ghi đích, quyền hiện tại, kết quả HTTP/RPC và thời điểm kiểm lại. Ví dụ, khi Admin khôi phục tự động kiểm duyệt, caller gửi cookie Staff từ đúng origin, App kiểm ghế và thời điểm xác thực trước khi cập nhật. Nếu xác thực quá hạn, trả `403 reauthentication_required` và giữ nguyên chế độ. [Hợp đồng phiên Staff](../domains/accounts/staff-session.md)

## Tương thích và thứ tự triển khai

| Loại thay đổi | Điều cần kiểm |
| --- | --- |
| Additive | Thử fixture mới với caller cũ. Field tùy chọn và giá trị enum mới có thể được các decoder xử lý khác nhau. |
| Behavioral | Ghi khác biệt về nghĩa, trạng thái hoặc cache và kiểm caller đang dựa vào hành vi cũ. |
| Breaking | Liệt kê các cặp phiên bản provider/caller còn phục vụ, thứ tự rollout, migration và bước khôi phục. |
| Retire | Tìm caller trong App, Web, Admin, mobile, worker, test và công cụ. Chốt thời điểm gỡ và kết quả của đường cũ. |
| Security | Thu hẹp quyền tại provider, giữ từ chối khi chưa xác minh được và kiểm tác động lên caller hợp lệ. |

1. Truy từ hành trình của caller tới owner. Chốt bề mặt, admission, lỗi, cache, replay và phiên bản kỳ vọng.
2. Cập nhật hợp đồng của provider, fixture thành công và từ chối. Viết test so sánh serialization của provider và test decoder tại các caller chịu ảnh hưởng.
3. Thêm adapter và use case theo yêu cầu của miền. Với lệnh ghi, kiểm lại principal, phạm vi và phiên bản ngay trước commit.
4. Với thao tác thuộc pilot, cập nhật catalog, chạy `cargo xtask api-reference` rồi `cargo xtask verify static api`. Guard so bốn trang, kiểm owner và fixture, phát hiện fixture mang tiền tố miền bị bỏ sót và đối chiếu mẫu đường dẫn cùng method với Axum. `test_selector` là bộ lọc tên test của App, gồm cả test PostgreSQL khi hành vi phụ thuộc transaction.
5. Chạy `cargo xtask verify api contract [--domain <d>]`, `cargo xtask verify api pg --domain <d>` hoặc `cargo xtask verify api live --scenario <s|all>` theo ranh giới bị chạm, rồi gọi thử thủ công trên stack scratch theo [kịch bản curl](../api/curl-examples.md) khi cần. Ghi lệnh, SHA và phạm vi đã kiểm vào PR. Trên macOS dùng [launcher theo ngân sách local](local-resource-budget.md).
