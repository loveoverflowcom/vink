# Tra cứu API Vink

<!-- Sinh bằng cargo xtask api-reference. -->

Danh mục gồm 217 thao tác HTTP và RPC. Các đường dẫn tương thích đang mount có mục riêng.

- [Product HTTP](product.md) — các route Product và probe sức khỏe App.
- [Staff HTTP](staff.md) — xác thực, phiên và kiểm duyệt.
- [Private RPC](private-rpc.md) — hợp đồng của hai dịch vụ qua Unix socket.
- [Inventory chuyển đổi Protobuf](protobuf-inventory.md) — gắn từng operation với surface, provider, caller, nhóm PR và trạng thái schema.
- [Kịch bản gọi thử bằng `curl`](curl-examples.md) — 7 hành trình caller trên stack scratch loopback (không lưu secret).

[Catalog của provider](../../services/vink-app/contracts/http/v1/catalog.toml) · [Quy trình cập nhật](../../docs/engineering/api-engineering.md)
