# Tra cứu API Vink

<!-- Sinh bằng cargo xtask api-reference. -->

Pilot gồm 61 cặp method/path. Các đường dẫn tương thích đang mount có mục riêng.

- [Product HTTP](product.md) — xác thực, phiên và xuất bản.
- [Staff HTTP](staff.md) — xác thực, phiên và kiểm duyệt.
- [Private RPC](private-rpc.md) — hợp đồng của hai dịch vụ qua Unix socket.
- [Kịch bản gọi thử bằng `curl`](curl-examples.md) — 7 hành trình caller trên stack scratch loopback (không lưu secret).

[Catalog của provider](../../services/vink-app/contracts/http/v1/catalog.toml) · [Quy trình cập nhật](../../docs/engineering/api-engineering.md)
